//! Mutations des projets, groupes et espaces (tâche 6). Chaque mutation valide tout avant d'écrire,
//! écrit en une transaction, puis publie `ProjectsChanged`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use nyris_protocol::v1;
use regex::Regex;

use super::discovery::db_err;
use super::{MAX_ICON, Projects, err, icon_ok, lock, normalize_color, path_key};
use crate::db::{Db, GroupRow, WorkspaceRow, now_ms};

/// Profondeur d'imbrication des groupes, groupe compris (spec §5.1).
const MAX_GROUP_DEPTH: usize = 6;

/// `f` en une transaction : l'erreur de protocole qu'il rend est rendue telle quelle (`f` ne l'a
/// rendue qu'avant toute écriture), une erreur SQLite annule tout.
fn write<T>(
    projects: &Projects,
    f: impl FnOnce(&Db) -> rusqlite::Result<Result<T, v1::Error>>,
) -> Result<T, v1::Error> {
    projects.db().in_transaction(f).map_err(db_err)?
}

/// Nom donné : sans blancs autour, non vide.
fn name(name: Option<String>) -> Result<Option<String>, v1::Error> {
    match name.map(|n| n.trim().to_owned()) {
        Some(n) if n.is_empty() => Err(err("invalid_name", "empty name")),
        n => Ok(n),
    }
}

/// Couleur donnée : `""` efface (`Some(None)`), sinon normalisée comme Orca.
fn color(color: Option<&str>) -> Result<Option<Option<String>>, v1::Error> {
    match color {
        None => Ok(None),
        Some("") => Ok(Some(None)),
        Some(c) => normalize_color(c)
            .map(|c| Some(Some(c)))
            .ok_or_else(|| err("invalid_argument", format!("invalid color {c:?}"))),
    }
}

/// Icône donnée : `""` efface, sinon un objet JSON avec un `type` texte, 400 Kio au plus.
fn icon(icon: String) -> Result<Option<String>, v1::Error> {
    if icon.is_empty() {
        return Ok(None);
    }
    let ok = icon.len() <= MAX_ICON
        && serde_json::from_str::<serde_json::Value>(&icon)
            .is_ok_and(|v| v["type"].is_string() && icon_ok(&v));
    if ok {
        Ok(Some(icon))
    } else {
        Err(err(
            "invalid_argument",
            "icon_json must be a JSON object with a text `type`, 400 KiB at most",
        ))
    }
}

pub(crate) fn project_update(projects: &Projects, req: v1::ProjectUpdate) -> Result<(), v1::Error> {
    let new_name = name(req.name)?;
    let badge = match color(req.badge_color.as_deref())? {
        Some(None) => return Err(err("invalid_argument", "a project needs a color")),
        c => c.flatten(),
    };
    let icon = req.icon_json.map(icon).transpose()?;
    if let Some(v) = &req.external_visibility
        && !matches!(v.as_str(), "show" | "hide")
    {
        return Err(err(
            "invalid_argument",
            format!("external_visibility must be show or hide, not {v:?}"),
        ));
    }
    write(projects, |db| {
        let Some(mut p) = db.projects()?.into_iter().find(|p| p.id == req.project_id) else {
            return Ok(Err(err(
                "unknown_project",
                format!("unknown project {}", req.project_id),
            )));
        };
        if let Some(g) = req.group_id.as_deref().filter(|g| !g.is_empty())
            && db.groups()?.iter().all(|r| r.id != g)
        {
            return Ok(Err(err("unknown_group", format!("unknown group {g}"))));
        }
        let checkout = match &req.shown_external_paths {
            None => None,
            Some(list) => {
                let local = db
                    .checkouts()?
                    .into_iter()
                    .find(|c| c.project_id == p.id && c.host_id == "local");
                let Some(mut c) = local else {
                    return Ok(Err(err(
                        "invalid_argument",
                        "project has no local checkout",
                    )));
                };
                c.shown_external_paths_json =
                    serde_json::to_string(&list.items).expect("liste de chaînes");
                Some(c)
            }
        };
        if let Some(n) = new_name {
            p.name = n;
        }
        if let Some(c) = badge {
            p.badge_color = c;
        }
        if let Some(i) = icon {
            p.icon_json = i;
        }
        if let Some(g) = req.group_id {
            p.group_id = (!g.is_empty()).then_some(g);
        }
        if let Some(r) = req.group_rank {
            p.group_rank = Some(r);
        }
        match req.hidden {
            Some(true) => p.hidden_at = p.hidden_at.or(Some(now_ms())),
            Some(false) => p.hidden_at = None,
            None => {}
        }
        if let Some(v) = req.external_visibility {
            p.external_visibility = v;
        }
        p.updated_at = now_ms();
        db.project_upsert(&p)?;
        if let Some(c) = checkout {
            db.checkout_upsert(&c)?;
        }
        Ok(Ok(()))
    })?;
    projects.changed();
    Ok(())
}

/// `group_id` vide : création (nom requis, `created_from = manual`) ; sinon mise à jour (`already_known`).
pub(crate) fn group_update(
    projects: &Projects,
    req: v1::GroupUpdate,
) -> Result<v1::Created, v1::Error> {
    let creating = req.group_id.is_empty();
    let new_name = name(req.name)?;
    if creating && new_name.is_none() {
        return Err(err("invalid_name", "a new group needs a name"));
    }
    let new_color = color(req.color.as_deref())?;
    let created = write(projects, |db| {
        let groups = db.groups()?;
        let now = now_ms();
        let mut g = if creating {
            GroupRow {
                id: uuid::Uuid::now_v7().to_string(),
                created_from: "manual".to_owned(),
                created_at: now,
                ..Default::default()
            }
        } else {
            match groups.iter().find(|g| g.id == req.group_id) {
                Some(g) => g.clone(),
                None => {
                    return Ok(Err(err(
                        "unknown_group",
                        format!("unknown group {}", req.group_id),
                    )));
                }
            }
        };
        if let Some(parent) = req.parent_group_id {
            if let Err(e) = check_group_parent(&groups, &g.id, &parent) {
                return Ok(Err(e));
            }
            g.parent_group_id = (!parent.is_empty()).then_some(parent);
        }
        if let Some(n) = new_name {
            g.name = n;
        }
        if let Some(r) = req.rank {
            g.rank = Some(r);
        }
        if let Some(c) = req.collapsed {
            g.collapsed = c;
        }
        if let Some(c) = new_color {
            g.color = c;
        }
        g.updated_at = now;
        db.group_upsert(&g)?;
        Ok(Ok(v1::Created {
            id: g.id,
            already_known: !creating,
        }))
    })?;
    projects.changed();
    Ok(created)
}

/// Le groupe `id` (nouveau ou non) peut-il aller sous `parent` (`""` : racine) ? Parent existant, ni
/// `id` ni l'un de ses descendants, et `MAX_GROUP_DEPTH` niveaux au plus, sous-arbre de `id` compris.
fn check_group_parent(groups: &[GroupRow], id: &str, parent: &str) -> Result<(), v1::Error> {
    if parent.is_empty() {
        return Ok(());
    }
    let parent_of: HashMap<&str, Option<&str>> = groups
        .iter()
        .map(|g| (g.id.as_str(), g.parent_group_id.as_deref()))
        .collect();
    if !parent_of.contains_key(parent) {
        return Err(err("unknown_group", format!("unknown group {parent}")));
    }
    let invalid = || {
        err(
            "invalid_parent",
            format!("group {parent} is {id} or under it"),
        )
    };
    // Profondeur de `parent` (1 à la racine). Bornée : une boucle en base ne bloque pas.
    let mut depth = 0;
    let mut cur = Some(parent);
    while let Some(c) = cur {
        if c == id || depth > groups.len() {
            return Err(invalid());
        }
        depth += 1;
        cur = parent_of.get(c).copied().flatten();
    }
    if depth + height(groups, id, groups.len()) > MAX_GROUP_DEPTH {
        return Err(err(
            "group_too_deep",
            format!("groups nest {MAX_GROUP_DEPTH} levels deep at most"),
        ));
    }
    Ok(())
}

/// Niveaux du sous-arbre du groupe `id`, lui compris ; `budget` borne la descente.
fn height(groups: &[GroupRow], id: &str, budget: usize) -> usize {
    let children = groups
        .iter()
        .filter(|g| g.parent_group_id.as_deref() == Some(id));
    match budget {
        0 => 1,
        _ => {
            1 + children
                .map(|g| height(groups, &g.id, budget - 1))
                .max()
                .unwrap_or(0)
        }
    }
}

/// Retire le groupe : ses sous-groupes et ses projets passent à son parent (la racine s'il n'en a
/// pas), ses espaces dossier sont oubliés. Rend leurs identifiants (leurs terminaux sont à fermer).
pub(crate) fn group_remove(projects: &Projects, group_id: &str) -> Result<Vec<String>, v1::Error> {
    let ids = write(projects, |db| {
        let groups = db.groups()?;
        let Some(parent) = groups
            .iter()
            .find(|g| g.id == group_id)
            .map(|g| g.parent_group_id.clone())
        else {
            return Ok(Err(err(
                "unknown_group",
                format!("unknown group {group_id}"),
            )));
        };
        let now = now_ms();
        // Explicitement : la clé étrangère (`SET NULL`) les enverrait à la racine.
        for mut g in groups
            .into_iter()
            .filter(|g| g.parent_group_id.as_deref() == Some(group_id))
        {
            g.parent_group_id.clone_from(&parent);
            g.updated_at = now;
            db.group_upsert(&g)?;
        }
        for mut p in db
            .projects()?
            .into_iter()
            .filter(|p| p.group_id.as_deref() == Some(group_id))
        {
            p.group_id.clone_from(&parent);
            p.updated_at = now;
            db.project_upsert(&p)?;
        }
        let ids: Vec<String> = db
            .workspaces()?
            .into_iter()
            .filter(|w| w.group_id.as_deref() == Some(group_id))
            .map(|w| w.id)
            .collect();
        forget_rows(db, &ids)?;
        // Espaces dossier : par cascade.
        db.group_delete(group_id)?;
        Ok(Ok(ids))
    })?;
    forgotten(projects, &ids);
    Ok(ids)
}

/// Lien de PR posable : `github:<n>` ou `gitlab:<n>`, `n` entier positif d'au plus 10 chiffres.
pub(crate) fn review_link_ok(link: &str) -> bool {
    static FORM: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(github|gitlab):[1-9][0-9]{0,9}$").expect("motif constant"));
    FORM.is_match(link) && number_fits(link)
}

/// Le numéro d'un lien `github:` / `gitlab:` tient dans le `uint32` du contrat (`ReviewGet.number`…) ;
/// les autres formes n'ont pas de numéro de ce genre.
fn number_fits(link: &str) -> bool {
    match link.split_once(':') {
        Some(("github" | "gitlab", n)) => n.parse::<u32>().is_ok(),
        _ => true,
    }
}

/// Lien de ticket posable : celui d'une PR, ou `linear:<espace>/<CLÉ-n>` et `jira:<site>/<CLÉ-n>` (J10).
pub(crate) fn issue_link_ok(link: &str) -> bool {
    static FORM: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^((github|gitlab):[1-9][0-9]{0,9}|(linear|jira):[a-z0-9][a-z0-9.-]{0,252}/[A-Z][A-Z0-9_]{0,31}-[1-9][0-9]{0,9})$",
        )
        .expect("motif constant")
    });
    FORM.is_match(link) && number_fits(link)
}

/// Lien donné : `""` délie (`Some(None)`), une forme refusée par `ok` est `invalid_argument`.
fn link(
    given: Option<String>,
    ok: fn(&str) -> bool,
    what: &str,
) -> Result<Option<Option<String>>, v1::Error> {
    match given {
        None => Ok(None),
        Some(l) if l.is_empty() => Ok(Some(None)),
        Some(l) if ok(&l) => Ok(Some(Some(l))),
        Some(l) => {
            // Le début seulement : la valeur peut être longue.
            let shown = &l[..l.floor_char_boundary(64)];
            Err(err("invalid_argument", format!("invalid {what} {shown:?}")))
        }
    }
}

/// Champs donnés de l'espace ; `""` efface `display_name` (nom automatique), `status`, le parent et
/// `base_ref` (retour à la base du projet). `base_ref` est rognée, jamais résolue ici (J5b la vérifie
/// là où elle sert) ; refusée en `invalid_argument` si elle commence par `-` (option de git) ou `^`
/// (refusé par `bases::commit`), contient un caractère de contrôle ou dépasse 256 octets. Liens :
/// `""` délie, une forme hors de `review_link_ok` / `issue_link_ok` est refusée sans rien écrire.
pub(crate) fn workspace_update(
    projects: &Projects,
    req: v1::WorkspaceUpdate,
) -> Result<(), v1::Error> {
    let base_ref = req.base_ref.as_deref().map(str::trim);
    if let Some(base) = base_ref
        && (base.starts_with(['-', '^']) || base.chars().any(char::is_control) || base.len() > 256)
    {
        // Le début seulement : la valeur peut être longue.
        let shown = &base[..base.floor_char_boundary(64)];
        return Err(err(
            "invalid_argument",
            format!("invalid base ref {shown:?}"),
        ));
    }
    let linked_review = link(req.linked_review, review_link_ok, "review link")?;
    let linked_issue = link(req.linked_issue, issue_link_ok, "issue link")?;
    write(projects, |db| {
        let Some(mut w) = db.workspace(&req.workspace_id)? else {
            return Ok(Err(unknown_workspace(&req.workspace_id)));
        };
        match req.parent_id.as_deref() {
            None => {}
            Some("") => (w.parent_id, w.parent_instance_id) = (None, None),
            Some(id) => match workspace_parent(db, &w, id)? {
                Ok(parent) => {
                    (w.parent_id, w.parent_instance_id) =
                        (Some(parent.id), Some(parent.instance_id));
                }
                Err(e) => return Ok(Err(e)),
            },
        }
        if let Some(n) = req.display_name {
            w.display_name = (!n.is_empty()).then_some(n);
        }
        if let Some(v) = req.display_name_pinned {
            w.display_name_pinned = v;
        }
        if let Some(v) = req.pinned {
            w.pinned = v;
        }
        if let Some(v) = req.unread {
            w.unread = v;
        }
        if let Some(v) = req.comment {
            w.comment = v;
        }
        if let Some(s) = req.status {
            w.status = (!s.is_empty()).then_some(s);
        }
        if let Some(v) = req.manual_order {
            w.manual_order = Some(v);
        }
        if let Some(base) = base_ref {
            w.base_ref = (!base.is_empty()).then(|| base.to_owned());
        }
        if let Some(links) = req.links {
            w.links_json = serde_json::to_string(&links.items).expect("liste de chaînes");
        }
        db.workspace_upsert(&w)?;
        if linked_review.is_some() || linked_issue.is_some() {
            let (review, issue) = db.workspace_links(&w.id)?;
            db.set_links(
                &w.id,
                linked_review.unwrap_or(review).as_deref(),
                linked_issue.unwrap_or(issue).as_deref(),
            )?;
        }
        Ok(Ok(()))
    })?;
    projects.changed();
    Ok(())
}

/// Rangs posés d'un coup (glisser-déposer, Alt-↑/↓) : tout ou rien, un seul `ProjectsChanged`.
pub(crate) fn rank_update(projects: &Projects, req: v1::RankUpdate) -> Result<(), v1::Error> {
    if req.ranks.is_empty() {
        return Ok(());
    }
    let mut seen = std::collections::HashSet::new();
    for r in &req.ranks {
        if !seen.insert((&r.kind, &r.id)) {
            return Err(err(
                "invalid_argument",
                format!("{} {} ranked twice", r.kind, r.id),
            ));
        }
        if !matches!(r.kind.as_str(), "workspace" | "project" | "group") {
            return Err(err(
                "invalid_argument",
                format!("unknown rank kind {:?}", r.kind),
            ));
        }
        if !r.value.is_finite() {
            return Err(err(
                "invalid_argument",
                format!("rank of {} is not finite", r.id),
            ));
        }
    }
    write(projects, |db| {
        let (mut spaces, mut list, mut groups) = (Vec::new(), db.projects()?, db.groups()?);
        // Tout vérifié avant la première écriture.
        for r in &req.ranks {
            let found = match r.kind.as_str() {
                "workspace" => match db.workspace(&r.id)? {
                    Some(w) => {
                        spaces.push((w, r.value));
                        true
                    }
                    None => return Ok(Err(unknown_workspace(&r.id))),
                },
                "project" => list.iter().any(|p| p.id == r.id),
                _ => groups.iter().any(|g| g.id == r.id),
            };
            if !found {
                let code = format!("unknown_{}", r.kind);
                return Ok(Err(err(&code, format!("unknown {} {}", r.kind, r.id))));
            }
        }
        let now = now_ms();
        for (mut w, value) in spaces {
            w.manual_order = Some(value);
            db.workspace_upsert(&w)?;
        }
        for r in &req.ranks {
            if let Some(p) = list
                .iter_mut()
                .find(|p| r.kind == "project" && p.id == r.id)
            {
                (p.group_rank, p.updated_at) = (Some(r.value), now);
                db.project_upsert(p)?;
            }
            if let Some(g) = groups
                .iter_mut()
                .find(|g| r.kind == "group" && g.id == r.id)
            {
                (g.rank, g.updated_at) = (Some(r.value), now);
                db.group_upsert(g)?;
            }
        }
        Ok(Ok(()))
    })?;
    projects.changed();
    Ok(())
}

fn unknown_workspace(id: &str) -> v1::Error {
    err("unknown_workspace", format!("unknown workspace {id}"))
}

/// L'espace `parent_id`, parent valide de `w` : un espace du même projet dont `w` n'est pas un
/// ancêtre (spec §5.11).
pub(super) fn workspace_parent(
    db: &Db,
    w: &WorkspaceRow,
    parent_id: &str,
) -> rusqlite::Result<Result<WorkspaceRow, v1::Error>> {
    let all = db.workspaces()?;
    let Some(parent) = all.iter().find(|x| x.id == parent_id) else {
        return Ok(Err(unknown_workspace(parent_id)));
    };
    let checkouts = db.checkouts()?;
    let project_of = |x: &WorkspaceRow| {
        let id = x.checkout_id.as_deref()?;
        checkouts
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.project_id.clone())
    };
    let invalid = || {
        err(
            "invalid_parent",
            format!("{parent_id} cannot be the parent of {}", w.id),
        )
    };
    if project_of(w).is_none() || project_of(w) != project_of(parent) {
        return Ok(Err(invalid()));
    }
    // Chaîne des ancêtres du parent, bornée : une boucle en base ne bloque pas.
    let mut cur = Some(parent_id);
    for _ in 0..=all.len() {
        match cur {
            Some(c) if c == w.id => return Ok(Err(invalid())),
            Some(c) => {
                cur = all
                    .iter()
                    .find(|x| x.id == c)
                    .and_then(|x| x.parent_id.as_deref())
            }
            None => return Ok(Ok(parent.clone())),
        }
    }
    Ok(Err(invalid()))
}

/// Oublie un espace disparu (`gone_at`) ou dossier, jamais la racine d'un projet : sa disposition, et
/// l'espace actif s'il l'était. Ses terminaux sont à fermer.
pub(crate) fn workspace_forget(projects: &Projects, id: &str) -> Result<(), v1::Error> {
    write(projects, |db| {
        let Some(w) = db.workspace(id)? else {
            return Ok(Err(unknown_workspace(id)));
        };
        // La racine d'un projet (par son chemin : un worktree lié ajouté par chemin est libellé
        // `worktree`) ne se recrée pas : elle part avec le projet, jamais seule.
        let root = match (&w.group_id, &w.checkout_id) {
            (None, Some(c)) => db.checkouts()?.into_iter().find(|k| &k.id == c),
            _ => None,
        };
        if root.is_some_and(|c| path_key(Path::new(&c.path)) == path_key(Path::new(&w.path))) {
            return Ok(Err(err(
                "invalid_argument",
                format!("workspace {id} is its project's root: remove the project instead"),
            )));
        }
        if w.gone_at.is_none() && w.kind != "folder" {
            return Ok(Err(err(
                "not_gone",
                format!("workspace {id} still exists on disk"),
            )));
        }
        forget_rows(db, &[w.id])?;
        db.workspace_delete(id)?;
        Ok(Ok(()))
    })?;
    forgotten(projects, &[id.to_owned()]);
    Ok(())
}

/// Ce qui survit en base aux espaces `ids` : leurs dispositions `ws:`, l'espace actif s'il en est, et
/// leurs sessions d'agents ouvertes (closes).
pub(super) fn forget_rows(db: &Db, ids: &[String]) -> rusqlite::Result<()> {
    // Sessions d'agents encore ouvertes : closes (`workspace_forgotten`), gardées dans l'historique (J6b).
    let now = crate::db::now_ms();
    let forgotten = crate::agents::sessions::EndReason::WorkspaceForgotten;
    for id in ids {
        db.layout_delete(&format!("ws:{id}"))?;
        crate::agents::sessions::close_workspace(db, id, now, forgotten)?;
    }
    if db
        .meta_get("active_workspace")?
        .is_some_and(|a| ids.contains(&a))
    {
        db.meta_set("active_workspace", None)?;
    }
    Ok(())
}

/// Espaces `ids` retirés de la base : leurs faits git aussi, puis `ProjectsChanged`.
pub(super) fn forgotten(projects: &Projects, ids: &[String]) {
    {
        let mut git = lock(&projects.git);
        for id in ids {
            git.remove(id);
        }
    }
    projects.changed();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{CheckoutRow, GroupRow, ProjectRow, WorkspaceRow};
    use crate::projects::MAX_ICON;
    use crate::projects::tests::projects_in;

    fn code<T: std::fmt::Debug>(r: Result<T, v1::Error>) -> String {
        r.expect_err("erreur attendue").code
    }

    fn uid() -> String {
        uuid::Uuid::now_v7().to_string()
    }

    /// Projet `git` et son emplacement `local` (identifiants uniques : verrous de relecture globaux).
    fn seed_project(p: &Projects) -> (String, String) {
        let (project, checkout) = (uid(), uid());
        let db = p.db();
        db.project_upsert(&ProjectRow {
            id: project.clone(),
            name: "P".into(),
            kind: "git".into(),
            badge_color: "#8b5cf6".into(),
            ..Default::default()
        })
        .unwrap();
        db.checkout_upsert(&CheckoutRow {
            id: checkout.clone(),
            project_id: project.clone(),
            host_id: "local".into(),
            path: format!("/nulle-part/{checkout}"),
            ..Default::default()
        })
        .unwrap();
        (project, checkout)
    }

    /// Espace `kind` de l'emplacement `checkout`, ou du groupe `group`.
    fn seed_ws(p: &Projects, checkout: Option<&str>, group: Option<&str>, kind: &str) -> String {
        let id = uid();
        p.db()
            .workspace_upsert(&WorkspaceRow {
                id: id.clone(),
                checkout_id: checkout.map(Into::into),
                group_id: group.map(Into::into),
                path: format!("/nulle-part/{id}"),
                kind: kind.into(),
                instance_id: format!("{id}-i"),
                origin: "external".into(),
                ..Default::default()
            })
            .unwrap();
        id
    }

    fn project(p: &Projects, id: &str) -> ProjectRow {
        let rows = p.db().projects().unwrap();
        rows.into_iter().find(|r| r.id == id).unwrap()
    }

    fn group(p: &Projects, id: &str) -> GroupRow {
        let rows = p.db().groups().unwrap();
        rows.into_iter().find(|r| r.id == id).unwrap()
    }

    fn ws(p: &Projects, id: &str) -> Option<WorkspaceRow> {
        p.db().workspace(id).unwrap()
    }

    fn changes(events: &mut tokio::sync::broadcast::Receiver<v1::Event>) -> usize {
        std::iter::from_fn(|| events.try_recv().ok())
            .filter(|e| matches!(e.kind, Some(v1::event::Kind::ProjectsChanged(_))))
            .count()
    }

    fn new_group(p: &Projects, name: &str, parent: Option<&str>) -> Result<String, v1::Error> {
        group_update(
            p,
            v1::GroupUpdate {
                name: Some(name.into()),
                parent_group_id: parent.map(Into::into),
                ..Default::default()
            },
        )
        .map(|c| c.id)
    }

    fn set_parent(p: &Projects, id: &str, parent: &str) -> Result<v1::Created, v1::Error> {
        group_update(
            p,
            v1::GroupUpdate {
                group_id: id.into(),
                parent_group_id: Some(parent.into()),
                ..Default::default()
            },
        )
    }

    #[test]
    fn project_update_fields() {
        let dir = tempfile::tempdir().unwrap();
        let p = projects_in(dir.path());
        let (id, checkout) = seed_project(&p);
        let g = new_group(&p, "G", None).unwrap();
        let mut events = p.events();
        let icon = r#"{"type":"lucide","name":"Box"}"#;
        project_update(
            &p,
            v1::ProjectUpdate {
                project_id: id.clone(),
                name: Some(" Nom ".into()),
                badge_color: Some("#ABC".into()),
                icon_json: Some(icon.into()),
                group_id: Some(g.clone()),
                group_rank: Some(3.0),
                hidden: Some(true),
                external_visibility: Some("show".into()),
                shown_external_paths: Some(v1::StringList {
                    items: vec!["/x".into()],
                }),
            },
        )
        .unwrap();
        assert_eq!(changes(&mut events), 1);
        let row = project(&p, &id);
        assert_eq!(row.name, "Nom");
        assert_eq!(row.badge_color, "#abc");
        assert_eq!(row.icon_json.as_deref(), Some(icon));
        assert_eq!(
            (row.group_id.as_deref(), row.group_rank),
            (Some(g.as_str()), Some(3.0))
        );
        assert_eq!(row.external_visibility, "show");
        let hidden_at = row.hidden_at.expect("hidden_at posé");
        assert!(row.updated_at > 0);
        let checkouts = p.db().checkouts().unwrap();
        let ck = checkouts.iter().find(|c| c.id == checkout).unwrap();
        assert_eq!(ck.shown_external_paths_json, r#"["/x"]"#);
        // Masqué à nouveau : la date reste.
        let again = v1::ProjectUpdate {
            project_id: id.clone(),
            hidden: Some(true),
            ..Default::default()
        };
        project_update(&p, again).unwrap();
        assert_eq!(project(&p, &id).hidden_at, Some(hidden_at));
        // Effacements.
        project_update(
            &p,
            v1::ProjectUpdate {
                project_id: id.clone(),
                icon_json: Some(String::new()),
                group_id: Some(String::new()),
                hidden: Some(false),
                ..Default::default()
            },
        )
        .unwrap();
        let row = project(&p, &id);
        assert_eq!(
            (row.icon_json, row.group_id, row.hidden_at),
            (None, None, None)
        );
        assert_eq!(changes(&mut events), 2);
        // Refus : rien d'écrit, rien de publié.
        let big = format!(r#"{{"type":"lucide","name":"{}"}}"#, "x".repeat(MAX_ICON));
        let image = r#"{"type":"image","src":"http://x/y.png"}"#;
        let cases = [
            (
                "unknown_project",
                v1::ProjectUpdate {
                    project_id: "nope".into(),
                    ..Default::default()
                },
            ),
            (
                "invalid_name",
                v1::ProjectUpdate {
                    name: Some("  ".into()),
                    ..Default::default()
                },
            ),
            (
                "invalid_argument",
                v1::ProjectUpdate {
                    badge_color: Some("red".into()),
                    ..Default::default()
                },
            ),
            (
                "invalid_argument",
                v1::ProjectUpdate {
                    icon_json: Some("texte".into()),
                    ..Default::default()
                },
            ),
            (
                "invalid_argument",
                v1::ProjectUpdate {
                    icon_json: Some(r#"{"name":"x"}"#.into()),
                    ..Default::default()
                },
            ),
            (
                "invalid_argument",
                v1::ProjectUpdate {
                    icon_json: Some(image.into()),
                    ..Default::default()
                },
            ),
            (
                "invalid_argument",
                v1::ProjectUpdate {
                    icon_json: Some(big),
                    ..Default::default()
                },
            ),
            (
                "unknown_group",
                v1::ProjectUpdate {
                    group_id: Some("nope".into()),
                    ..Default::default()
                },
            ),
            (
                "invalid_argument",
                v1::ProjectUpdate {
                    external_visibility: Some("maybe".into()),
                    ..Default::default()
                },
            ),
        ];
        for (i, (want, mut req)) in cases.into_iter().enumerate() {
            if req.project_id.is_empty() {
                req.project_id = id.clone();
            }
            // Un champ valide à côté : la mise à jour n'est pas partielle.
            req.badge_color.get_or_insert_with(|| "#123456".into());
            assert_eq!(code(project_update(&p, req)), want, "cas {i}");
        }
        assert_eq!(changes(&mut events), 0);
        assert_eq!(project(&p, &id).badge_color, "#abc");
    }

    #[test]
    fn group_create_nest_and_limits() {
        let dir = tempfile::tempdir().unwrap();
        let p = projects_in(dir.path());
        let mut events = p.events();
        let root = new_group(&p, "1", None).unwrap();
        let g = group(&p, &root);
        assert_eq!((g.name.as_str(), g.created_from.as_str()), ("1", "manual"));
        assert!(g.created_at > 0 && g.parent_group_id.is_none());
        assert_eq!(changes(&mut events), 1);
        // Six niveaux en tout.
        let mut chain = vec![root.clone()];
        for level in 2..=6 {
            let id = new_group(&p, &level.to_string(), chain.last().map(String::as_str)).unwrap();
            chain.push(id);
        }
        assert_eq!(code(new_group(&p, "7", Some(&chain[5]))), "group_too_deep");
        // Sous-arbre déplacé : sa hauteur compte.
        let x = new_group(&p, "x", None).unwrap();
        new_group(&p, "y", Some(&x)).unwrap();
        assert_eq!(code(set_parent(&p, &x, &chain[4])), "group_too_deep");
        let moved = set_parent(&p, &x, &chain[3]).unwrap();
        assert_eq!((moved.id.as_str(), moved.already_known), (x.as_str(), true));
        assert_eq!(
            group(&p, &x).parent_group_id.as_deref(),
            Some(chain[3].as_str())
        );
        // Cycles.
        assert_eq!(code(set_parent(&p, &root, &chain[2])), "invalid_parent");
        assert_eq!(code(set_parent(&p, &root, &root)), "invalid_parent");
        // Racine, renommage, repli, couleur.
        set_parent(&p, &x, "").unwrap();
        group_update(
            &p,
            v1::GroupUpdate {
                group_id: x.clone(),
                name: Some("X".into()),
                rank: Some(2.0),
                collapsed: Some(true),
                color: Some("#ABCDEF".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let gx = group(&p, &x);
        assert_eq!(gx.parent_group_id, None);
        assert_eq!(
            (gx.name.as_str(), gx.rank, gx.collapsed),
            ("X", Some(2.0), true)
        );
        assert_eq!(gx.color.as_deref(), Some("#abcdef"));
        // Refus.
        assert_eq!(code(new_group(&p, " ", None)), "invalid_name");
        assert_eq!(
            code(group_update(&p, v1::GroupUpdate::default())),
            "invalid_name"
        );
        assert_eq!(code(new_group(&p, "z", Some("nope"))), "unknown_group");
        assert_eq!(code(set_parent(&p, "nope", "")), "unknown_group");
        let red = v1::GroupUpdate {
            group_id: x.clone(),
            color: Some("red".into()),
            ..Default::default()
        };
        assert_eq!(code(group_update(&p, red)), "invalid_argument");
    }

    #[test]
    fn group_remove_lifts_members() {
        let dir = tempfile::tempdir().unwrap();
        let p = projects_in(dir.path());
        let top = new_group(&p, "top", None).unwrap();
        let mid = new_group(&p, "mid", Some(&top)).unwrap();
        let low = new_group(&p, "low", Some(&mid)).unwrap();
        let (pr, checkout) = seed_project(&p);
        project_update(
            &p,
            v1::ProjectUpdate {
                project_id: pr.clone(),
                group_id: Some(mid.clone()),
                ..Default::default()
            },
        )
        .unwrap();
        let folder = seed_ws(&p, None, Some(&mid), "folder");
        let main = seed_ws(&p, Some(&checkout), None, "main");
        {
            let db = p.db();
            db.layout_set(&format!("ws:{folder}"), "t", None)
                .unwrap()
                .unwrap();
            db.meta_set("active_workspace", Some(&folder)).unwrap();
        }
        let mut events = p.events();
        assert_eq!(group_remove(&p, &mid).unwrap(), [folder.as_str()]);
        assert_eq!(changes(&mut events), 1);
        assert_eq!(
            group(&p, &low).parent_group_id.as_deref(),
            Some(top.as_str())
        );
        assert_eq!(project(&p, &pr).group_id.as_deref(), Some(top.as_str()));
        assert!(ws(&p, &folder).is_none() && ws(&p, &main).is_some());
        {
            let db = p.db();
            let layout = db.layout_get(&format!("ws:{folder}")).unwrap();
            assert_eq!(layout, (String::new(), 0));
            assert_eq!(db.meta_get("active_workspace").unwrap(), None);
            assert!(db.groups().unwrap().iter().all(|g| g.id != mid));
        }
        // Groupe racine : ses membres reviennent à la racine.
        assert!(group_remove(&p, &top).unwrap().is_empty());
        assert_eq!(group(&p, &low).parent_group_id, None);
        assert_eq!(project(&p, &pr).group_id, None);
        assert_eq!(code(group_remove(&p, "nope")), "unknown_group");
    }

    #[test]
    fn workspace_update_fields() {
        let dir = tempfile::tempdir().unwrap();
        let p = projects_in(dir.path());
        let (_, checkout) = seed_project(&p);
        let id = seed_ws(&p, Some(&checkout), None, "worktree");
        let mut events = p.events();
        workspace_update(
            &p,
            v1::WorkspaceUpdate {
                workspace_id: id.clone(),
                display_name: Some("Nom".into()),
                display_name_pinned: Some(true),
                pinned: Some(true),
                unread: Some(true),
                comment: Some("note".into()),
                status: Some("in-review".into()),
                manual_order: Some(1.5),
                parent_id: None,
                links: Some(v1::StringList {
                    items: vec!["https://exemple.test".into()],
                }),
                base_ref: None,
                linked_review: None,
                linked_issue: None,
            },
        )
        .unwrap();
        assert_eq!(changes(&mut events), 1);
        let w = ws(&p, &id).unwrap();
        assert_eq!(w.display_name.as_deref(), Some("Nom"));
        assert!(w.display_name_pinned && w.pinned && w.unread);
        assert_eq!(
            (w.comment.as_str(), w.status.as_deref()),
            ("note", Some("in-review"))
        );
        assert_eq!(w.manual_order, Some(1.5));
        assert_eq!(w.links_json, r#"["https://exemple.test"]"#);
        workspace_update(
            &p,
            v1::WorkspaceUpdate {
                workspace_id: id.clone(),
                display_name: Some(String::new()),
                comment: Some(String::new()),
                status: Some(String::new()),
                links: Some(v1::StringList::default()),
                ..Default::default()
            },
        )
        .unwrap();
        let w = ws(&p, &id).unwrap();
        assert_eq!((w.display_name, w.status), (None, None));
        assert_eq!((w.comment.as_str(), w.links_json.as_str()), ("", "[]"));
        assert!(w.pinned, "champ absent : inchangé");
        let unknown = v1::WorkspaceUpdate {
            workspace_id: "nope".into(),
            ..Default::default()
        };
        assert_eq!(code(workspace_update(&p, unknown)), "unknown_workspace");
    }

    /// `base_ref` rognée, `""` revient au défaut du projet, une valeur dangereuse est refusée sans rien
    /// écrire ; l'instantané la rend.
    #[test]
    fn base_ref_set_and_cleared() {
        let dir = tempfile::tempdir().unwrap();
        let p = projects_in(dir.path());
        let (_, checkout) = seed_project(&p);
        let id = seed_ws(&p, Some(&checkout), None, "worktree");
        let set = |base: &str| {
            workspace_update(
                &p,
                v1::WorkspaceUpdate {
                    workspace_id: id.clone(),
                    base_ref: Some(base.into()),
                    ..Default::default()
                },
            )
        };
        set("origin/dev ").unwrap();
        assert_eq!(ws(&p, &id).unwrap().base_ref.as_deref(), Some("origin/dev"));
        let snapshot = p.snapshot(&Default::default()).unwrap();
        let shown = snapshot.workspaces.iter().find(|w| w.id == id).unwrap();
        assert_eq!(shown.base_ref, "origin/dev");
        for bad in ["-x", " -x", "^main", "a\nb", "a\u{7f}", &"r".repeat(257)] {
            assert_eq!(code(set(bad)), "invalid_argument", "{bad:?}");
        }
        // Une valeur trop longue n'est pas répétée en entier.
        let long = set(&"é".repeat(5000)).unwrap_err();
        assert!(long.message.len() < 200, "{}", long.message);
        assert_eq!(ws(&p, &id).unwrap().base_ref.as_deref(), Some("origin/dev"));
        set(&"r".repeat(256)).unwrap();
        set("").unwrap();
        assert_eq!(ws(&p, &id).unwrap().base_ref, None);
    }

    /// Liens posés, déliés par `""`, une forme inconnue refusée sans rien écrire ; l'instantané les rend.
    /// Un champ absent garde l'autre lien.
    #[test]
    fn links_set_cleared_and_validated() {
        let dir = tempfile::tempdir().unwrap();
        let p = projects_in(dir.path());
        let (_, checkout) = seed_project(&p);
        let id = seed_ws(&p, Some(&checkout), None, "worktree");
        let set = |review: Option<&str>, issue: Option<&str>| {
            workspace_update(
                &p,
                v1::WorkspaceUpdate {
                    workspace_id: id.clone(),
                    linked_review: review.map(Into::into),
                    linked_issue: issue.map(Into::into),
                    ..Default::default()
                },
            )
        };
        let links = || p.db().workspace_links(&id).unwrap();
        set(Some("github:412"), Some("gitlab:45")).unwrap();
        assert_eq!(
            links(),
            (Some("github:412".into()), Some("gitlab:45".into()))
        );
        let snapshot = p.snapshot(&Default::default()).unwrap();
        let shown = snapshot.workspaces.iter().find(|w| w.id == id).unwrap();
        assert_eq!(
            (shown.linked_review.as_str(), shown.linked_issue.as_str()),
            ("github:412", "gitlab:45")
        );
        for issue in [
            "linear:acme/ABC-12",
            "jira:acme.atlassian.net/PROJ-7",
            "github:4294967295",
        ] {
            set(None, Some(issue)).unwrap();
            assert_eq!(links().1.as_deref(), Some(issue));
        }
        assert_eq!(links().0.as_deref(), Some("github:412"), "review gardé");
        for bad in [
            "gh:1",
            "github:0",
            "github:-1",
            "github:01",
            "github:12345678901",
            "github:4294967296",
            "gitlab:9999999999",
            " github:1",
            "github:1\n",
            "GitHub:1",
        ] {
            assert_eq!(code(set(Some(bad), None)), "invalid_argument", "{bad:?}");
            assert_eq!(code(set(None, Some(bad))), "invalid_argument", "{bad:?}");
        }
        for bad in [
            "linear:ABC-12",
            "jira:acme.atlassian.net/abc-1",
            "linear:acme/ABC-0",
            "jira:-acme/PROJ-1",
        ] {
            assert_eq!(code(set(None, Some(bad))), "invalid_argument", "{bad:?}");
        }
        assert_eq!(
            code(set(Some("linear:acme/ABC-12"), None)),
            "invalid_argument"
        );
        // Un refus n'écrit rien, même l'autre champ valide.
        assert_eq!(
            code(set(Some("github:1"), Some("gh:1"))),
            "invalid_argument"
        );
        assert_eq!(links().0.as_deref(), Some("github:412"));
        set(Some(""), None).unwrap();
        assert_eq!(links(), (None, Some("github:4294967295".into())));
        set(None, Some("")).unwrap();
        assert_eq!(links(), (None, None));
        // Un message de refus ne répète pas une valeur longue en entier.
        let long = set(Some(&"é".repeat(5000)), None).unwrap_err();
        assert!(long.message.len() < 200, "{}", long.message);
    }

    #[test]
    fn set_parent_rules() {
        let dir = tempfile::tempdir().unwrap();
        let p = projects_in(dir.path());
        let (_, c1) = seed_project(&p);
        let (_, c2) = seed_project(&p);
        let a = seed_ws(&p, Some(&c1), None, "main");
        let b = seed_ws(&p, Some(&c1), None, "worktree");
        let other = seed_ws(&p, Some(&c2), None, "main");
        let g = new_group(&p, "g", None).unwrap();
        let folder = seed_ws(&p, None, Some(&g), "folder");
        let parent = |id: &str, parent: &str| {
            workspace_update(
                &p,
                v1::WorkspaceUpdate {
                    workspace_id: id.into(),
                    parent_id: Some(parent.into()),
                    ..Default::default()
                },
            )
        };
        parent(&b, &a).unwrap();
        let w = ws(&p, &b).unwrap();
        assert_eq!(w.parent_id.as_deref(), Some(a.as_str()));
        assert_eq!(w.parent_instance_id, Some(format!("{a}-i")));
        assert_eq!(code(parent(&a, &b)), "invalid_parent");
        assert_eq!(code(parent(&a, &a)), "invalid_parent");
        assert_eq!(code(parent(&a, &other)), "invalid_parent");
        assert_eq!(code(parent(&folder, &a)), "invalid_parent");
        assert_eq!(code(parent(&a, "nope")), "unknown_workspace");
        parent(&b, "").unwrap();
        let w = ws(&p, &b).unwrap();
        assert_eq!((w.parent_id, w.parent_instance_id), (None, None));
    }

    #[test]
    fn forget_only_gone_or_folder() {
        let dir = tempfile::tempdir().unwrap();
        let p = projects_in(dir.path());
        let (_, checkout) = seed_project(&p);
        let live = seed_ws(&p, Some(&checkout), None, "worktree");
        let gone = seed_ws(&p, Some(&checkout), None, "worktree");
        let g = new_group(&p, "g", None).unwrap();
        let folder = seed_ws(&p, None, Some(&g), "folder");
        {
            let db = p.db();
            let mut w = db.workspace(&gone).unwrap().unwrap();
            w.gone_at = Some(1);
            db.workspace_upsert(&w).unwrap();
            db.layout_set(&format!("ws:{gone}"), "t", None)
                .unwrap()
                .unwrap();
            db.meta_set("active_workspace", Some(&gone)).unwrap();
        }
        assert_eq!(code(workspace_forget(&p, &live)), "not_gone");
        assert_eq!(code(workspace_forget(&p, "nope")), "unknown_workspace");
        // Une session d'agent ouverte dans l'espace oublié : close, gardée (J6b).
        let session = crate::db::SessionRow {
            id: uid(),
            terminal_id: "t".into(),
            workspace_id: Some(gone.clone()),
            agent: "claude".into(),
            session_id: "s".into(),
            cwd: "/nulle-part".into(),
            state: "idle".into(),
            ..Default::default()
        };
        p.db().session_open(&session).unwrap();
        let mut events = p.events();
        workspace_forget(&p, &gone).unwrap();
        let rows = p.db().sessions_of("t").unwrap();
        assert_eq!(rows[0].end_reason.as_deref(), Some("workspace_forgotten"));
        assert_eq!(changes(&mut events), 1);
        assert!(ws(&p, &gone).is_none() && ws(&p, &live).is_some());
        {
            let db = p.db();
            let layout = db.layout_get(&format!("ws:{gone}")).unwrap();
            assert_eq!(layout, (String::new(), 0));
            assert_eq!(db.meta_get("active_workspace").unwrap(), None);
        }
        workspace_forget(&p, &folder).unwrap();
        assert!(ws(&p, &folder).is_none());
        // Racine d'un projet (chemin de son emplacement, sans groupe) : jamais oubliée, même disparue,
        // même libellée `worktree` (worktree lié ajouté par chemin).
        for (kind, gone) in [
            ("folder", false),
            ("main", false),
            ("main", true),
            ("worktree", false),
        ] {
            let (_, checkout) = seed_project(&p);
            let root = seed_ws(&p, Some(&checkout), None, kind);
            {
                let db = p.db();
                let mut w = db.workspace(&root).unwrap().unwrap();
                w.path = format!("/nulle-part/{checkout}/");
                w.gone_at = gone.then_some(1);
                db.workspace_upsert(&w).unwrap();
            }
            let got = code(workspace_forget(&p, &root));
            assert_eq!(got, "invalid_argument", "{kind}, disparu : {gone}");
            assert!(ws(&p, &root).is_some());
        }
    }

    fn rank(kind: &str, id: &str, value: f64) -> v1::Rank {
        v1::Rank {
            kind: kind.into(),
            id: id.into(),
            value,
        }
    }

    /// Un identifiant inconnu au milieu : `unknown_workspace`, et aucun rang posé, pas même ceux
    /// d'avant lui.
    #[test]
    fn rank_update_is_all_or_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let p = projects_in(dir.path());
        let (project, checkout) = seed_project(&p);
        let a = seed_ws(&p, Some(&checkout), None, "worktree");
        let g = new_group(&p, "g", None).unwrap();
        let mut events = p.events();
        let ranks = vec![
            rank("workspace", &a, 5000.),
            rank("project", &project, 7.),
            rank("workspace", "nope", 1.),
            rank("group", &g, 3.),
        ];
        let got = rank_update(&p, v1::RankUpdate { ranks });
        assert_eq!(code(got), "unknown_workspace");
        assert_eq!(ws(&p, &a).unwrap().manual_order, None);
        assert_eq!(self::project(&p, &project).group_rank, None);
        assert_eq!(group(&p, &g).rank, None);
        assert_eq!(changes(&mut events), 0);
        for (kind, code_) in [("project", "unknown_project"), ("group", "unknown_group")] {
            let ranks = vec![rank(kind, "nope", 1.)];
            assert_eq!(code(rank_update(&p, v1::RankUpdate { ranks })), code_);
        }
        let ranks = vec![rank("carte", &a, 1.)];
        assert_eq!(
            code(rank_update(&p, v1::RankUpdate { ranks })),
            "invalid_argument"
        );
        let ranks = vec![
            rank("workspace", &a, 5000.),
            rank("project", &project, 7.),
            rank("group", &g, 3.),
        ];
        rank_update(&p, v1::RankUpdate { ranks }).unwrap();
        assert_eq!(ws(&p, &a).unwrap().manual_order, Some(5000.));
        assert_eq!(self::project(&p, &project).group_rank, Some(7.));
        assert_eq!(group(&p, &g).rank, Some(3.));
    }

    #[test]
    fn rank_update_rejects_nan() {
        let dir = tempfile::tempdir().unwrap();
        let p = projects_in(dir.path());
        let (_, checkout) = seed_project(&p);
        let a = seed_ws(&p, Some(&checkout), None, "worktree");
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let ranks = vec![rank("workspace", &a, v)];
            assert_eq!(
                code(rank_update(&p, v1::RankUpdate { ranks })),
                "invalid_argument"
            );
        }
        assert_eq!(ws(&p, &a).unwrap().manual_order, None);
    }

    /// Le même `(kind, id)` deux fois : refusé, rien d'écrit (pas de dernier gagnant).
    #[test]
    fn rank_update_refuses_duplicates() {
        let dir = tempfile::tempdir().unwrap();
        let p = projects_in(dir.path());
        let (project, checkout) = seed_project(&p);
        let a = seed_ws(&p, Some(&checkout), None, "worktree");
        let ranks = vec![
            rank("workspace", &a, 1.),
            rank("project", &project, 2.),
            rank("workspace", &a, 3.),
        ];
        let got = rank_update(&p, v1::RankUpdate { ranks });
        assert_eq!(code(got), "invalid_argument");
        assert_eq!(ws(&p, &a).unwrap().manual_order, None);
        assert_eq!(self::project(&p, &project).group_rank, None);
    }

    /// Trois rangs : un seul `ProjectsChanged`, abonné avant l'appel.
    #[test]
    fn rank_update_sends_one_change() {
        let dir = tempfile::tempdir().unwrap();
        let p = projects_in(dir.path());
        let (_, checkout) = seed_project(&p);
        let ids: Vec<String> = (0..3)
            .map(|_| seed_ws(&p, Some(&checkout), None, "worktree"))
            .collect();
        let mut events = p.events();
        let ranks = ids
            .iter()
            .enumerate()
            .map(|(i, id)| rank("workspace", id, 3000. - i as f64 * 1000.))
            .collect();
        rank_update(&p, v1::RankUpdate { ranks }).unwrap();
        assert!(matches!(
            events.try_recv().map(|e| e.kind),
            Ok(Some(v1::event::Kind::ProjectsChanged(_)))
        ));
        assert!(events.try_recv().is_err(), "un seul changement");
        assert_eq!(ws(&p, &ids[2]).unwrap().manual_order, Some(1000.));
        // Sans rang : ni écriture ni changement annoncé.
        rank_update(&p, v1::RankUpdate { ranks: Vec::new() }).unwrap();
        assert!(events.try_recv().is_err(), "liste vide : rien");
    }
}
