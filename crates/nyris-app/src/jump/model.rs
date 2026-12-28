//! Palette de saut ⌘J : candidats et sections, sans vue. D'après Orca (MIT, commit `aa011193`) :
//! `cmd-j/palette-section-render-cap.ts` (50 lignes par section, « Voir plus » +20) et
//! `worktree-jump/`. Valeurs et comportement seulement, code écrit pour Nyris.
//!
//! Indices J5d (`#123`, `!45`, état des vérifications) : `worktree-palette-evidence.ts:169-203` et
//! `cmd-j/worktree-checks-review-index.ts`, même commit.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::path::Path;

use nyris_protocol::v1;
use nyris_runtime::tabs::Doc;

use crate::palette::fuzzy::rank_by;
use crate::sidebar::plan;
use crate::sidebar::text_order::compare_text;

pub(crate) const RECENT_TABS: usize = 6;
pub(crate) const RECENT_SPACES: usize = 5;
pub(crate) const SECTION_CAP: usize = 50;
pub(crate) const MORE_STEP: usize = 20;
pub(crate) const MAX_QUERY: usize = 2048;

/// Mots-clés des ports d'un espace (J5e) : `3000`, `:3000`, `localhost:3000` chacun. Les ports
/// seulement : jamais le nom ni la commande du processus, écrits par lui.
fn port_keywords(ports: &[u32]) -> Vec<String> {
    ports
        .iter()
        .flat_map(|p| [p.to_string(), format!(":{p}"), format!("localhost:{p}")])
        .collect()
}

/// Un espace ; `id` `""` : « Hors projet ».
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SpaceItem {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) project_id: String,
    pub(crate) project: String,
    /// Branche, nom du dossier, projet, PR et issue (`#412 <titre>`).
    pub(crate) keywords: Vec<String>,
    /// PR et issue de l'espace, de l'instantané : `#412 Ajoute…` / `!45 …` (échappés, tronqués).
    pub(crate) hint: String,
}

/// Titre d'une PR ou d'une issue montré au plus, en caractères.
const HINT_TITLE: usize = 60;

/// `#412 <titre>` (GitHub), `!45 <titre>` (MR GitLab), `#7 <titre>` (issue) ; titre de l'hébergeur
/// échappé (`hyperlink::display`) et tronqué. Rien d'inconnu : vide.
fn item_hint(provider: &str, number: u32, title: &str, review: bool) -> String {
    if number == 0 {
        return String::new();
    }
    let sigil = if review && provider == "gitlab" {
        '!'
    } else {
        '#'
    };
    let mut short: String = title.chars().take(HINT_TITLE).collect();
    if title.chars().count() > HINT_TITLE {
        short.push('…');
    }
    let short = crate::terminal::hyperlink::display(&short);
    format!("{sigil}{number} {short}").trim_end().to_owned()
}

/// `#412`, `!45`, ou l'URL `https` d'une PR, d'une MR ou d'une issue : de quoi créer un espace depuis
/// l'hébergeur (« Créer un espace depuis #n »).
pub(crate) fn item_query(query: &str) -> bool {
    let number = |n: &str| !n.is_empty() && n.len() <= 9 && n.bytes().all(|b| b.is_ascii_digit());
    if let Some(n) = query.strip_prefix('#').or_else(|| query.strip_prefix('!')) {
        return number(n);
    }
    query.starts_with("https://")
        && !query.contains(char::is_whitespace)
        && ["/pull/", "/issues/", "/-/merge_requests/"]
            .iter()
            .any(|k| query.contains(k))
}

/// PR de l'espace affiché, de l'instantané : « Ouvrir la PR ».
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CurrentReview {
    pub(crate) project: String,
    pub(crate) forge: v1::ForgeRef,
    pub(crate) number: u32,
    pub(crate) title: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TabItem {
    pub(crate) space: String,
    pub(crate) space_label: String,
    pub(crate) tab: String,
    pub(crate) title: String,
    pub(crate) dir: String,
    pub(crate) project_id: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ProjectItem {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) group_id: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct GroupItem {
    pub(crate) id: String,
    /// « Work › Nested ».
    pub(crate) path: String,
    pub(crate) parent: String,
}

/// Terminal d'agent qui a besoin de vous (J6c) : `blocked`, ou `done` non vu.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NeedItem {
    pub(crate) space: String,
    pub(crate) space_label: String,
    pub(crate) project_id: String,
    pub(crate) tab: String,
    pub(crate) terminal: String,
    /// Libellé de la pastille : « Claude attend votre permission ».
    pub(crate) label: String,
    /// Titre de la session de l'agent ; vide : aucun.
    pub(crate) title: String,
    pub(crate) rank: u8,
    pub(crate) since_ms: i64,
}

/// Les terminaux qui ont besoin de vous, triés par rang puis du plus récent au plus ancien.
pub(crate) fn sort_needs(needs: &mut [NeedItem]) {
    needs.sort_by(|a, b| {
        a.rank
            .cmp(&b.rank)
            .then(b.since_ms.cmp(&a.since_ms))
            .then(a.terminal.cmp(&b.terminal))
    });
}

/// Ce que la palette montre, figé à son ouverture.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Candidates {
    pub(crate) spaces: Vec<SpaceItem>,
    pub(crate) recent_spaces: Vec<String>,
    pub(crate) projects: Vec<ProjectItem>,
    pub(crate) groups: Vec<GroupItem>,
    pub(crate) tabs: Vec<TabItem>,
    pub(crate) current_tab: Option<(String, String)>,
    /// Espace affiché : projet de la ligne « Créer », cible de « Supprimer l'espace ».
    pub(crate) current_space: String,
    pub(crate) current_review: Option<CurrentReview>,
    /// Terminaux qui ont besoin de vous (J6c), triés (`sort_needs`).
    pub(crate) needs: Vec<NeedItem>,
}

/// Espace proposé : « Hors projet », ou présent dans `snap`, ni disparu, ni d'un projet masqué.
pub(crate) fn live(snap: &v1::ProjectSnapshot, space: &str) -> bool {
    let hidden = |id: &str| {
        snap.projects
            .iter()
            .any(|p| p.id == id && p.hidden_at.is_some())
    };
    space.is_empty()
        || snap
            .workspaces
            .iter()
            .any(|w| w.id == space && w.gone_at.is_none() && !hidden(&w.project_id))
}

/// Candidats de l'instantané `snap` et des documents `docs` (`(espace, document, titres,
/// dossiers)`, titres et dossiers dans l'ordre de la barre) ; `history` : espaces récents par
/// activation.
pub(crate) fn candidates(
    snap: &v1::ProjectSnapshot,
    docs: &[(String, Doc, Vec<String>, Vec<String>)],
    history: &[String],
    current_space: &str,
) -> Candidates {
    let project_name = |id: &str| {
        snap.projects
            .iter()
            .find(|p| p.id == id)
            .map_or(String::new(), |p| p.name.clone())
    };
    let group_name = |id: &str| {
        snap.groups
            .iter()
            .find(|g| g.id == id)
            .map_or(String::new(), |g| g.name.clone())
    };
    let mut spaces = vec![SpaceItem {
        id: String::new(),
        label: "Hors projet".into(),
        project_id: String::new(),
        project: String::new(),
        keywords: Vec::new(),
        hint: String::new(),
    }];
    for w in &snap.workspaces {
        if !live(snap, &w.id) {
            continue;
        }
        // Un dossier n'a pas de projet : son groupe en tient lieu.
        let project = if w.project_id.is_empty() {
            group_name(&w.group_id)
        } else {
            project_name(&w.project_id)
        };
        let folder = Path::new(&w.path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned());
        // Aucun appel : PR et issue telles que l'instantané les porte.
        let review = w.review.as_ref().map_or(String::new(), |r| {
            item_hint(&r.provider, r.number, &r.title, true)
        });
        let issue = w.issue.as_ref().map_or(String::new(), |i| {
            item_hint(&i.provider, i.number, &i.title, false)
        });
        let hint = [review.as_str(), issue.as_str()]
            .into_iter()
            .filter(|h| !h.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let keywords = [
            Some(w.branch.clone()),
            folder,
            Some(project.clone()),
            Some(review),
            Some(issue),
        ]
        .into_iter()
        .flatten()
        .filter(|k| !k.is_empty())
        .chain(port_keywords(&w.ports))
        .collect();
        spaces.push(SpaceItem {
            id: w.id.clone(),
            label: plan::label(w),
            project_id: w.project_id.clone(),
            project,
            keywords,
            hint,
        });
    }
    let kept = |id: &str| spaces.iter().any(|s| s.id == id);
    let mut recent_spaces: Vec<String> = history
        .iter()
        .filter(|id| *id != current_space && kept(id))
        .cloned()
        .collect();
    let mut others: Vec<&v1::Workspace> = snap
        .workspaces
        .iter()
        .filter(|w| w.id != current_space && kept(&w.id) && !recent_spaces.contains(&w.id))
        .collect();
    others.sort_by_key(|w| Reverse(w.last_activity_at));
    recent_spaces.extend(others.into_iter().map(|w| w.id.clone()));
    let mut projects: Vec<ProjectItem> = snap
        .projects
        .iter()
        .filter(|p| p.hidden_at.is_none())
        .map(|p| ProjectItem {
            id: p.id.clone(),
            name: p.name.clone(),
            group_id: p.group_id.clone(),
        })
        .collect();
    projects.sort_by(|a, b| compare_text(&a.name, &b.name).then_with(|| a.id.cmp(&b.id)));
    let groups = snap
        .groups
        .iter()
        .map(|g| GroupItem {
            id: g.id.clone(),
            path: group_path(snap, g),
            parent: g.parent_group_id.clone(),
        })
        .collect();
    // L'espace courant, puis les récents, puis les autres dans l'ordre des espaces.
    let rank = |space: &str| {
        if space == current_space {
            return 0;
        }
        match recent_spaces.iter().position(|r| r == space) {
            Some(at) => 1 + at,
            None => {
                1 + recent_spaces.len() + spaces.iter().position(|s| s.id == space).unwrap_or(0)
            }
        }
    };
    let mut kept_docs: Vec<_> = docs.iter().filter(|(space, ..)| kept(space)).collect();
    kept_docs.sort_by_key(|(space, ..)| rank(space));
    let mut tabs = Vec::new();
    let mut current_tab = None;
    for (space, doc, titles, dirs) in kept_docs {
        let item = spaces.iter().find(|s| s.id == *space).expect("gardé");
        if *space == current_space {
            current_tab = doc.active.clone().map(|t| (space.clone(), t));
        }
        // `mru` du plus récent au plus ancien, puis les onglets jamais activés, dans l'ordre de la
        // barre.
        let mut order: Vec<usize> = Vec::new();
        for id in doc.mru.iter().rev() {
            if let Some(at) = doc.tabs.iter().position(|t| t.id == *id)
                && !order.contains(&at)
            {
                order.push(at);
            }
        }
        order.extend(
            (0..doc.tabs.len())
                .filter(|at| !order.contains(at))
                .collect::<Vec<_>>(),
        );
        for at in order {
            tabs.push(TabItem {
                space: space.clone(),
                space_label: item.label.clone(),
                tab: doc.tabs[at].id.clone(),
                title: titles.get(at).cloned().unwrap_or_default(),
                dir: dirs.get(at).cloned().unwrap_or_default(),
                project_id: item.project_id.clone(),
            });
        }
    }
    let current_review = snap
        .workspaces
        .iter()
        .find(|w| w.id == current_space)
        .and_then(|w| {
            let r = w.review.as_ref().filter(|r| r.number > 0)?;
            let p = snap.projects.iter().find(|p| p.id == w.project_id)?;
            Some(CurrentReview {
                project: p.id.clone(),
                forge: p.forge.clone()?,
                number: r.number,
                title: r.title.clone(),
            })
        });
    Candidates {
        spaces,
        recent_spaces,
        projects,
        groups,
        tabs,
        current_tab,
        current_space: current_space.to_owned(),
        current_review,
        needs: Vec::new(),
    }
}

/// « Work › Nested » : les groupes parents d'abord (une boucle de parents s'arrête).
fn group_path(snap: &v1::ProjectSnapshot, group: &v1::ProjectGroup) -> String {
    let mut names = vec![group.name.clone()];
    let mut parent = group.parent_group_id.as_str();
    while let Some(g) = snap.groups.iter().find(|g| g.id == parent) {
        if names.len() > snap.groups.len() {
            break;
        }
        names.push(g.name.clone());
        parent = &g.parent_group_id;
    }
    names.reverse();
    names.join(" › ")
}

/// `project_id` passe `filter` : un groupe prend ses projets et ceux de ses sous-groupes.
fn in_filter(c: &Candidates, filter: &Filter, project_id: &str) -> bool {
    match filter {
        Filter::All => true,
        Filter::Project(id) => project_id == id,
        Filter::Group(id) => {
            let mut groups = vec![id.as_str()];
            let mut at = 0;
            while at < groups.len() {
                let parent = groups[at];
                groups.extend(
                    c.groups
                        .iter()
                        .filter(|g| g.parent == parent && !groups.contains(&g.id.as_str()))
                        .map(|g| g.id.as_str())
                        .collect::<Vec<_>>(),
                );
                at += 1;
            }
            c.projects
                .iter()
                .any(|p| p.id == project_id && groups.contains(&p.group_id.as_str()))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Filter {
    All,
    Project(String),
    Group(String),
}

/// Ce que Tab / Maj-Tab parcourent en boucle : `All`, puis les projets par nom.
pub(crate) fn filters(c: &Candidates) -> Vec<Filter> {
    std::iter::once(Filter::All)
        .chain(c.projects.iter().map(|p| Filter::Project(p.id.clone())))
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum QuickAction {
    NewTab,
    NewSpace,
    /// Graphe git de l'espace (J5c).
    OpenGraph,
    /// Modifications de l'espace (J5b).
    OpenChanges,
    /// Page de la PR de l'espace affiché (J5d), si elle est connue.
    OpenReview(CurrentReview),
    /// Passe la palette en `Mode::NewWindow`.
    OpenInNewWindow,
    /// Toujours l'espace affiché ; jamais « Hors projet ».
    DeleteSpace {
        id: String,
        name: String,
    },
}

impl QuickAction {
    pub(crate) fn label(&self) -> String {
        match self {
            Self::NewTab => "Nouvel onglet de terminal".into(),
            Self::NewSpace => "Nouvel espace…".into(),
            Self::OpenGraph => "Ouvrir le graphe".into(),
            Self::OpenChanges => "Ouvrir les modifications".into(),
            Self::OpenReview(r) => match r.forge.provider.as_str() {
                "gitlab" => format!("Ouvrir la MR !{}", r.number),
                _ => format!("Ouvrir la PR #{}", r.number),
            },
            Self::OpenInNewWindow => "Ouvrir dans une nouvelle fenêtre…".into(),
            Self::DeleteSpace { name, .. } => format!("Supprimer l'espace « {name} »…"),
        }
    }
}

/// Ce que la palette fait d'un espace choisi : l'afficher (`Jump`), ou l'ouvrir dans une nouvelle
/// fenêtre (`NewWindow`, espaces seulement).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    #[default]
    Jump,
    NewWindow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    /// J6c : toujours la première section.
    NeedsYou,
    RecentTabs,
    RecentSpaces,
    Create,
    Spaces,
    Projects,
    Groups,
    Tabs,
    Actions,
}

impl Kind {
    pub(crate) fn heading(self) -> &'static str {
        match self {
            Self::NeedsYou => "A besoin de vous",
            Self::RecentTabs => "Onglets récents",
            Self::RecentSpaces => "Espaces récents",
            Self::Create => "",
            Self::Spaces => "Espaces",
            Self::Projects => "Projets",
            Self::Groups => "Groupes",
            Self::Tabs => "Onglets ouverts",
            Self::Actions => "Actions",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Target {
    Space(String),
    Tab {
        space: String,
        tab: String,
    },
    Narrow(Filter),
    Create {
        project: Option<String>,
        name: String,
    },
    /// « Créer un espace depuis #n » : le dialogue en mode « Smart », la recherche faite.
    CreateFrom {
        project: Option<String>,
        query: String,
    },
    Action(QuickAction),
    More(Kind),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    pub(crate) label: String,
    pub(crate) detail: String,
    pub(crate) target: Target,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Section {
    pub(crate) kind: Kind,
    pub(crate) rows: Vec<Row>,
}

/// Requête de plus de `MAX_QUERY` octets.
#[derive(Debug, PartialEq)]
pub(crate) struct TooLong;

/// Sections montrées pour `query` sous `filter` ; chacune coupée à `shown[kind]` (défaut
/// `SECTION_CAP`), suivie de « Voir plus (N) » s'il en reste N. `Mode::NewWindow` : « Espaces
/// récents » (champ vide) ou « Espaces » seulement, sans création ni actions.
pub(crate) fn sections(
    c: &Candidates,
    query: &str,
    filter: &Filter,
    shown: &HashMap<Kind, usize>,
    mode: Mode,
) -> Result<Vec<Section>, TooLong> {
    let jump = mode == Mode::Jump;
    if query.len() > MAX_QUERY {
        return Err(TooLong);
    }
    let query = query.trim();
    let keep = |project_id: &str| in_filter(c, filter, project_id);
    let mut out = Vec::new();
    let mut push = |kind, rows: Vec<Row>| {
        if !rows.is_empty() {
            out.push(Section { kind, rows });
        }
    };
    // J6c : les terminaux qui ont besoin de vous, en tête ; l'onglet courant n'est pas omis.
    if jump {
        let needs: Vec<&NeedItem> = c.needs.iter().filter(|n| keep(&n.project_id)).collect();
        let needs: Vec<&NeedItem> = if query.is_empty() {
            needs
        } else {
            rank_by(
                query,
                &needs,
                |n| n.label.clone(),
                |n| vec![n.space_label.clone(), n.title.clone()],
            )
            .into_iter()
            .copied()
            .collect()
        };
        let rows = needs.into_iter().map(need_row).collect();
        push(Kind::NeedsYou, cap(Kind::NeedsYou, rows, shown));
    }
    if query.is_empty() {
        let tabs = c
            .tabs
            .iter()
            .filter(|t| keep(&t.project_id))
            .filter(|t| c.current_tab != Some((t.space.clone(), t.tab.clone())))
            .take(RECENT_TABS)
            .map(tab_row)
            .collect();
        if jump {
            push(Kind::RecentTabs, tabs);
        }
        let spaces = c
            .recent_spaces
            .iter()
            .filter_map(|id| c.spaces.iter().find(|s| s.id == *id))
            .filter(|s| keep(&s.project_id))
            .take(RECENT_SPACES)
            .map(space_row)
            .collect();
        push(Kind::RecentSpaces, spaces);
        return Ok(out);
    }
    let candidates: Vec<&SpaceItem> = c.spaces.iter().filter(|s| keep(&s.project_id)).collect();
    let ranked = rank_by(
        query,
        &candidates,
        |s| s.label.clone(),
        |s| s.keywords.clone(),
    );
    if ranked.is_empty() && jump {
        let project = match filter {
            Filter::Project(id) => Some(id.clone()),
            _ => c
                .spaces
                .iter()
                .find(|s| s.id == c.current_space)
                .map(|s| s.project_id.clone())
                .filter(|p| !p.is_empty()),
        };
        let detail = project
            .as_ref()
            .and_then(|id| c.projects.iter().find(|p| p.id == *id))
            .map_or(String::new(), |p| p.name.clone());
        let row = if item_query(query) {
            let shown = crate::terminal::hyperlink::display(query);
            Row {
                label: format!("Créer un espace depuis {shown}"),
                detail,
                target: Target::CreateFrom {
                    project,
                    query: query.to_owned(),
                },
            }
        } else {
            Row {
                label: format!("Créer l'espace « {query} »"),
                detail,
                target: Target::Create {
                    project,
                    name: query.to_owned(),
                },
            }
        };
        push(Kind::Create, vec![row]);
    }
    // Groupés par projet : les projets dans l'ordre de leur meilleur espace, les espaces par score.
    let mut grouped: Vec<&SpaceItem> = Vec::new();
    for s in &ranked {
        let same = |o: &SpaceItem| o.project_id == s.project_id && o.project == s.project;
        if !grouped.iter().any(|g| same(g)) {
            grouped.extend(ranked.iter().map(|o| **o).filter(|o| same(o)));
        }
    }
    push(
        Kind::Spaces,
        cap(
            Kind::Spaces,
            grouped.into_iter().map(space_row).collect(),
            shown,
        ),
    );
    if !jump {
        return Ok(out);
    }
    if *filter == Filter::All {
        let projects = rank_by(
            query,
            &c.projects,
            |p| p.name.clone(),
            |_| Vec::<String>::new(),
        )
        .into_iter()
        .map(|p| Row {
            label: p.name.clone(),
            detail: "Projet".into(),
            target: Target::Narrow(Filter::Project(p.id.clone())),
        })
        .collect();
        push(Kind::Projects, cap(Kind::Projects, projects, shown));
        let groups = rank_by(
            query,
            &c.groups,
            |g| g.path.clone(),
            |_| Vec::<String>::new(),
        )
        .into_iter()
        .map(|g| Row {
            label: g.path.clone(),
            detail: "Groupe".into(),
            target: Target::Narrow(Filter::Group(g.id.clone())),
        })
        .collect();
        push(Kind::Groups, cap(Kind::Groups, groups, shown));
    }
    let tabs: Vec<&TabItem> = c.tabs.iter().filter(|t| keep(&t.project_id)).collect();
    let tabs = rank_by(query, &tabs, |t| t.title.clone(), |t| vec![t.dir.clone()])
        .into_iter()
        .map(|t| tab_row(t))
        .collect();
    push(Kind::Tabs, cap(Kind::Tabs, tabs, shown));
    let mut actions = vec![
        QuickAction::NewTab,
        QuickAction::NewSpace,
        QuickAction::OpenInNewWindow,
        QuickAction::OpenGraph,
        QuickAction::OpenChanges,
    ];
    if let Some(r) = &c.current_review {
        actions.push(QuickAction::OpenReview(r.clone()));
    }
    if let Some(s) = c
        .spaces
        .iter()
        .find(|s| s.id == c.current_space && !s.id.is_empty())
    {
        actions.push(QuickAction::DeleteSpace {
            id: s.id.clone(),
            name: s.label.clone(),
        });
    }
    let actions = rank_by(query, &actions, QuickAction::label, |_| {
        Vec::<String>::new()
    })
    .into_iter()
    .map(|a| Row {
        label: a.label(),
        detail: "Action".into(),
        target: Target::Action(a.clone()),
    })
    .collect();
    push(Kind::Actions, cap(Kind::Actions, actions, shown));
    Ok(out)
}

/// `rows` coupées à `shown[kind]` (défaut `SECTION_CAP`), suivies de « Voir plus (N) » s'il en reste.
fn cap(kind: Kind, mut rows: Vec<Row>, shown: &HashMap<Kind, usize>) -> Vec<Row> {
    let n = shown.get(&kind).copied().unwrap_or(SECTION_CAP);
    if rows.len() > n {
        let more = rows.len() - n;
        rows.truncate(n);
        rows.push(Row {
            label: format!("Voir plus ({more})"),
            detail: String::new(),
            target: Target::More(kind),
        });
    }
    rows
}

/// Espace : son libellé, son projet (« Hors projet » : rien), puis sa PR et son issue.
fn space_row(s: &SpaceItem) -> Row {
    let detail = match (s.project.is_empty(), s.hint.is_empty()) {
        (_, true) => s.project.clone(),
        (true, false) => s.hint.clone(),
        (false, false) => format!("{} · {}", s.project, s.hint),
    };
    Row {
        label: s.label.clone(),
        detail,
        target: Target::Space(s.id.clone()),
    }
}

/// Onglet : son titre, « <espace> · <dossier> ».
/// Ligne d'un terminal qui a besoin de vous : libellé de la pastille, « <espace> · <titre> ».
fn need_row(n: &NeedItem) -> Row {
    let detail = if n.title.is_empty() {
        n.space_label.clone()
    } else {
        format!("{} · {}", n.space_label, n.title)
    };
    Row {
        label: n.label.clone(),
        detail,
        target: Target::Tab {
            space: n.space.clone(),
            tab: n.tab.clone(),
        },
    }
}

fn tab_row(t: &TabItem) -> Row {
    let detail = if t.dir.is_empty() {
        t.space_label.clone()
    } else {
        format!("{} · {}", t.space_label, t.dir)
    };
    Row {
        label: t.title.clone(),
        detail,
        target: Target::Tab {
            space: t.space.clone(),
            tab: t.tab.clone(),
        },
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::sidebar::plan::fixture;

    /// Document v2 aux onglets `t-<id>` (un terminal chacun), `active` et `mru` (du plus ancien au
    /// plus récent) donnés.
    pub(crate) fn doc(ids: &[&str], active: &str, mru: &[&str]) -> Doc {
        let tabs: Vec<String> = ids
            .iter()
            .map(|id| format!(r#"{{"id":"t-{id}","tree":{{"terminal":"{id}","active":true}}}}"#))
            .collect();
        let mru: Vec<String> = mru.iter().map(|id| format!(r#""t-{id}""#)).collect();
        let json = format!(
            r#"{{"v":2,"tabs":[{}],"active":"t-{active}","mru":[{}]}}"#,
            tabs.join(","),
            mru.join(",")
        );
        nyris_runtime::tabs::parse_doc(&json).unwrap().unwrap()
    }

    /// `(espace, document, titres, dossiers)` : titres `<id>`, dossiers vides.
    fn entry(space: &str, doc: Doc) -> (String, Doc, Vec<String>, Vec<String>) {
        let titles = doc
            .tabs
            .iter()
            .map(|t| t.id.trim_start_matches("t-").to_owned())
            .collect();
        let dirs = vec![String::new(); doc.tabs.len()];
        (space.to_owned(), doc, titles, dirs)
    }

    fn none() -> HashMap<Kind, usize> {
        HashMap::new()
    }

    fn kinds(s: &[Section]) -> Vec<Kind> {
        s.iter().map(|s| s.kind).collect()
    }

    fn labels(s: &Section) -> Vec<&str> {
        s.rows.iter().map(|r| r.label.as_str()).collect()
    }

    fn section(s: &[Section], kind: Kind) -> &Section {
        s.iter().find(|s| s.kind == kind).expect("section")
    }

    fn three_spaces() -> Candidates {
        let docs = [
            entry("", doc(&["m1", "m2"], "m1", &["m2", "m1"])),
            // Courant : `a1` actif ; `mru` : a3 puis a1 ; a2 et a4 jamais activés.
            entry("w2", doc(&["a1", "a2", "a3", "a4"], "a1", &["a3", "a1"])),
            entry("feat-a", doc(&["b1", "b2"], "b2", &["b1", "b2"])),
        ];
        candidates(&fixture(), &docs, &["feat-a".to_owned()], "w2")
    }

    fn need(terminal: &str, space: &str, label: &str, rank: u8, since_ms: i64) -> NeedItem {
        NeedItem {
            space: space.into(),
            space_label: space.into(),
            project_id: String::new(),
            tab: format!("t-{terminal}"),
            terminal: terminal.into(),
            label: label.into(),
            title: String::new(),
            rank,
            since_ms,
        }
    }

    /// J6c : « A besoin de vous » avant « Onglets récents » ; deux `blocked` et un `done` non vu triés
    /// par rang puis récence.
    #[test]
    fn needs_you_section_first() {
        let mut c = three_spaces();
        c.needs = vec![
            need("d", "w2", "Claude a fini", 3, 50),
            need("x", "w2", "Claude attend votre permission", 0, 10),
            need("y", "feat-a", "Codex attend votre réponse", 0, 20),
        ];
        sort_needs(&mut c.needs);
        let s = sections(&c, "", &Filter::All, &none(), Mode::Jump).unwrap();
        assert_eq!(
            kinds(&s),
            [Kind::NeedsYou, Kind::RecentTabs, Kind::RecentSpaces]
        );
        assert_eq!(Kind::NeedsYou.heading(), "A besoin de vous");
        assert_eq!(
            labels(&s[0]),
            [
                "Codex attend votre réponse",
                "Claude attend votre permission",
                "Claude a fini"
            ]
        );
        assert_eq!(s[0].rows[0].detail, "feat-a");
        assert_eq!(
            s[0].rows[0].target,
            Target::Tab {
                space: "feat-a".into(),
                tab: "t-y".into()
            }
        );
    }

    #[test]
    fn needs_you_filtered_by_query() {
        let mut c = three_spaces();
        let mut titled = need("x", "w2", "Claude attend votre permission", 0, 10);
        titled.title = "Corriger le login".into();
        c.needs = vec![titled, need("y", "feat-a", "Codex a fini", 3, 20)];
        let s = sections(&c, "login", &Filter::All, &none(), Mode::Jump).unwrap();
        assert_eq!(s[0].kind, Kind::NeedsYou);
        assert_eq!(labels(&s[0]), ["Claude attend votre permission"]);
        assert_eq!(s[0].rows[0].detail, "w2 · Corriger le login");
    }

    #[test]
    fn no_section_without_needs() {
        let c = three_spaces();
        for q in ["", "a"] {
            let s = sections(&c, q, &Filter::All, &none(), Mode::Jump).unwrap();
            assert!(!kinds(&s).contains(&Kind::NeedsYou));
        }
    }

    #[test]
    fn empty_query_shows_recents() {
        let c = three_spaces();
        let s = sections(&c, "", &Filter::All, &none(), Mode::Jump).unwrap();
        assert_eq!(kinds(&s), [Kind::RecentTabs, Kind::RecentSpaces]);
        // L'espace courant par `mru` (a1, courant, omis ; a3), ses autres dans l'ordre de la barre,
        // puis les récents (feat-a : b2, b1), puis les autres (main) : 6 au plus.
        assert_eq!(
            labels(&s[0]),
            ["a3", "a2", "a4", "b2", "b1", "m1"],
            "{:#?}",
            s[0]
        );
        assert_eq!(s[0].rows[0].detail, "w2");
        assert_eq!(
            s[0].rows[0].target,
            Target::Tab {
                space: "w2".into(),
                tab: "t-a3".into()
            }
        );
        // Historique, puis `last_activity_at` décroissant ; ni l'espace courant, ni « Hors projet »
        // absent de l'historique.
        assert_eq!(
            labels(&s[1]),
            ["feat-a", "Zeta", "api-y", "feat-b", "gitlab-mr"]
        );
        assert_eq!(s[1].rows[1].detail, "orca");
        assert_eq!(s[1].rows[1].target, Target::Space("Zeta".into()));
    }

    #[test]
    fn typed_query_section_order() {
        let mut c = three_spaces();
        c.tabs[0].title = "outil".into();
        let s = sections(&c, "o", &Filter::All, &none(), Mode::Jump).unwrap();
        assert_eq!(
            kinds(&s),
            [
                Kind::Spaces,
                Kind::Projects,
                Kind::Groups,
                Kind::Tabs,
                Kind::Actions
            ]
        );
        let projects = section(&s, Kind::Projects);
        assert_eq!(projects.rows[0].label, "orca");
        assert_eq!(projects.rows[0].detail, "Projet");
        assert_eq!(
            projects.rows[0].target,
            Target::Narrow(Filter::Project("p-orca".into()))
        );
        let groups = section(&s, Kind::Groups);
        assert!(labels(groups).contains(&"Work › Nested"), "{groups:#?}");
        assert!(groups.rows.iter().all(|r| r.detail == "Groupe"));
        let actions = section(&s, Kind::Actions);
        assert!(actions.rows.iter().all(|r| r.detail == "Action"));
        assert!(
            labels(actions).contains(&"Ouvrir dans une nouvelle fenêtre…"),
            "{actions:#?}"
        );
        assert_eq!(section(&s, Kind::Tabs).rows[0].label, "outil");
    }

    /// `Mode::NewWindow` : « api » → la seule section « Espaces » ; une saisie sans espace ne
    /// propose pas de le créer ; champ vide → « Espaces récents » seulement.
    #[test]
    fn new_window_mode_lists_spaces_only() {
        let c = three_spaces();
        let s = sections(&c, "api", &Filter::All, &none(), Mode::NewWindow).unwrap();
        assert_eq!(kinds(&s), [Kind::Spaces]);
        assert!(
            s[0].rows
                .iter()
                .all(|r| matches!(r.target, Target::Space(_)))
        );
        let s = sections(&c, "zzz", &Filter::All, &none(), Mode::NewWindow).unwrap();
        assert!(s.is_empty(), "{s:#?}");
        let s = sections(&c, "", &Filter::All, &none(), Mode::NewWindow).unwrap();
        assert_eq!(kinds(&s), [Kind::RecentSpaces]);
    }

    #[test]
    fn spaces_grouped_by_project() {
        let c = three_spaces();
        let s = sections(&c, "a", &Filter::All, &none(), Mode::Jump).unwrap();
        let spaces = section(&s, Kind::Spaces);
        let projects: Vec<&str> = spaces.rows.iter().map(|r| r.detail.as_str()).collect();
        // Chaque projet d'un seul tenant.
        let mut seen: Vec<&str> = Vec::new();
        for (i, p) in projects.iter().enumerate() {
            if i == 0 || projects[i - 1] != *p {
                assert!(!seen.contains(p), "{p} coupé : {projects:?}");
                seen.push(p);
            }
        }
        assert!(seen.len() >= 3, "{seen:?}");
        // Le projet du meilleur espace d'abord : « api » (libellé) avant « orca » (mot-clé).
        let first = crate::palette::fuzzy::rank_by(
            "a",
            &c.spaces,
            |s| s.label.clone(),
            |s| s.keywords.clone(),
        )[0]
        .project
        .clone();
        assert_eq!(projects[0], first);
    }

    /// « 5173 » (ou « :5173 », « localhost:5173 ») : l'espace qui écoute ce port en tête des espaces.
    #[test]
    fn port_finds_space() {
        let mut snap = fixture();
        let ws = snap
            .workspaces
            .iter_mut()
            .find(|w| w.id == "feat-a")
            .unwrap();
        ws.ports = vec![3000, 5173];
        let label = plan::label(ws);
        let c = candidates(&snap, &[], &[], "w2");
        for query in ["5173", ":5173", "localhost:5173"] {
            let s = sections(&c, query, &Filter::All, &none(), Mode::Jump).unwrap();
            assert_eq!(labels(section(&s, Kind::Spaces))[0], label, "{query}");
        }
    }

    #[test]
    fn tab_title_beats_dir() {
        let mut c = three_spaces();
        c.tabs[0].title = "serveur".into();
        c.tabs[0].dir = "api".into();
        c.tabs[1].title = "api".into();
        let s = sections(&c, "api", &Filter::All, &none(), Mode::Jump).unwrap();
        let tabs = section(&s, Kind::Tabs);
        assert_eq!(labels(tabs)[..2], ["api", "serveur"]);
        assert_eq!(tabs.rows[1].detail, "w2 · api");
    }

    #[test]
    fn create_row_only_when_no_space_matches() {
        let c = three_spaces();
        let s = sections(&c, "zzz", &Filter::All, &none(), Mode::Jump).unwrap();
        assert_eq!(s[0].kind, Kind::Create);
        assert_eq!(
            s[0].rows,
            [Row {
                label: "Créer l'espace « zzz »".into(),
                detail: "orca".into(),
                target: Target::Create {
                    project: Some("p-orca".into()),
                    name: "zzz".into()
                },
            }]
        );
        // Sous un filtre de projet : ce projet.
        let lab = Filter::Project("p-lab".into());
        let s = sections(&c, "zzz", &lab, &none(), Mode::Jump).unwrap();
        assert_eq!(s[0].rows[0].detail, "lab");
        let s = sections(&c, "api", &Filter::All, &none(), Mode::Jump).unwrap();
        assert!(!kinds(&s).contains(&Kind::Create));
    }

    #[test]
    fn cap_and_more() {
        let mut snap = v1::ProjectSnapshot {
            projects: vec![v1::Project {
                id: "p-big".into(),
                name: "big".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        for i in 0..60 {
            snap.workspaces.push(v1::Workspace {
                id: format!("wk{i:02}"),
                project_id: "p-big".into(),
                path: format!("/r/wk{i:02}"),
                ..Default::default()
            });
        }
        let c = candidates(&snap, &[], &[], "");
        let s = sections(&c, "wk", &Filter::All, &none(), Mode::Jump).unwrap();
        let spaces = section(&s, Kind::Spaces);
        assert_eq!(spaces.rows.len(), 51);
        let more = spaces.rows.last().unwrap();
        assert_eq!(more.label, "Voir plus (10)");
        assert_eq!(more.target, Target::More(Kind::Spaces));
        let shown = HashMap::from([(Kind::Spaces, SECTION_CAP + MORE_STEP)]);
        let s = sections(&c, "wk", &Filter::All, &shown, Mode::Jump).unwrap();
        let spaces = section(&s, Kind::Spaces);
        assert_eq!(spaces.rows.len(), 60);
        assert!(
            spaces
                .rows
                .iter()
                .all(|r| !matches!(r.target, Target::More(_)))
        );
    }

    #[test]
    fn query_over_2_kib_is_refused() {
        let c = three_spaces();
        assert!(sections(&c, &"a".repeat(2048), &Filter::All, &none(), Mode::Jump).is_ok());
        assert_eq!(
            sections(&c, &"a".repeat(2049), &Filter::All, &none(), Mode::Jump),
            Err(TooLong)
        );
    }

    #[test]
    fn project_and_group_filters() {
        let c = three_spaces();
        // Groupe parent : ses projets (orca) et ceux de son sous-groupe (lab).
        let work = Filter::Group("g-work".into());
        let s = sections(&c, "a", &work, &none(), Mode::Jump).unwrap();
        assert!(!kinds(&s).contains(&Kind::Projects));
        assert!(!kinds(&s).contains(&Kind::Groups));
        let spaces = section(&s, Kind::Spaces);
        let details: Vec<&str> = spaces.rows.iter().map(|r| r.detail.as_str()).collect();
        assert!(
            details.contains(&"lab") && details.contains(&"orca"),
            "{details:?}"
        );
        assert!(
            details.iter().all(|d| ["lab", "orca"].contains(d)),
            "{details:?}"
        );
        // Projet : ses espaces seulement, récents compris.
        let lab = Filter::Project("p-lab".into());
        let s = sections(&c, "", &lab, &none(), Mode::Jump).unwrap();
        assert_eq!(kinds(&s), [Kind::RecentSpaces]);
        assert_eq!(labels(&s[0]), ["gitlab-mr", "lab"]);
        let s = sections(&c, "a", &lab, &none(), Mode::Jump).unwrap();
        let spaces = section(&s, Kind::Spaces);
        assert!(spaces.rows.iter().all(|r| r.detail == "lab"));
    }

    #[test]
    fn gone_and_hidden_excluded() {
        let docs = [
            entry("", doc(&["m1"], "m1", &[])),
            entry("old", doc(&["o1"], "o1", &[])),
            // Espace supprimé : son document reste à la liaison.
            entry("ghost", doc(&["g1"], "g1", &[])),
            entry("w2", doc(&["a1"], "a1", &[])),
        ];
        let history: Vec<String> = ["old", "gone", "ghost", "", "w2"].map(String::from).into();
        let c = candidates(&fixture(), &docs, &history, "api");
        let ids: Vec<&str> = c.spaces.iter().map(|s| s.id.as_str()).collect();
        for absent in ["old", "gone", "ghost"] {
            assert!(!ids.contains(&absent), "{absent}");
            assert!(!c.recent_spaces.iter().any(|r| r == absent), "{absent}");
            assert!(!c.tabs.iter().any(|t| t.space == absent), "{absent}");
        }
        assert!(!c.projects.iter().any(|p| p.id == "p-old"));
        // « Hors projet » gardé, à sa place dans l'historique.
        assert_eq!(c.recent_spaces[..2], ["", "w2"]);
        let main = c.spaces.iter().find(|s| s.id.is_empty()).unwrap();
        assert_eq!(
            (main.label.as_str(), main.project.as_str()),
            ("Hors projet", "")
        );
        let tabs: Vec<&str> = c.tabs.iter().map(|t| t.space.as_str()).collect();
        assert_eq!(tabs, ["", "w2"]);
    }

    #[test]
    fn filters_cycle_order() {
        let c = three_spaces();
        let names: Vec<Filter> = ["p-api", "p-empty", "p-ext", "p-lab", "p-orca", "p-shared"]
            .into_iter()
            .map(|p| Filter::Project(p.into()))
            .collect();
        let mut expected = vec![Filter::All];
        expected.extend(names);
        assert_eq!(filters(&c), expected);
    }

    /// Indices de PR et d'issue tirés de l'instantané (aucun appel) : `#412 <titre>` cherchable et
    /// montré, titre échappé ; « Ouvrir la PR #412 » pour l'espace affiché.
    #[test]
    fn hints_from_cache_no_calls() {
        let mut snap = fixture();
        snap.projects[0].forge = Some(v1::ForgeRef {
            provider: "github".into(),
            host: "github.com".into(),
            repo: "o/r".into(),
            ..Default::default()
        });
        let project = snap.projects[0].id.clone();
        let w = snap.workspaces.iter_mut().find(|w| w.id == "w2").unwrap();
        w.project_id = project;
        w.review = Some(v1::ReviewSummary {
            provider: "github".into(),
            number: 412,
            title: "Ajoute\u{202e} la page".into(),
            ..Default::default()
        });
        w.issue = Some(v1::IssueSummary {
            provider: "github".into(),
            number: 7,
            title: "Bogue".into(),
            ..Default::default()
        });
        let c = candidates(&snap, &[], &[], "w2");
        let s = sections(&c, "#412", &Filter::All, &none(), Mode::Jump).unwrap();
        let spaces = section(&s, Kind::Spaces);
        assert_eq!(spaces.rows[0].target, Target::Space("w2".into()));
        assert!(
            spaces.rows[0]
                .detail
                .ends_with("#412 Ajoute\\u{202e} la page · #7 Bogue"),
            "{:?}",
            spaces.rows[0].detail
        );
        assert!(!kinds(&s).contains(&Kind::Create), "un espace répond");
        let s = sections(&c, "ouvrir", &Filter::All, &none(), Mode::Jump).unwrap();
        let actions = labels(section(&s, Kind::Actions));
        for a in [
            "Ouvrir la PR #412",
            "Ouvrir le graphe",
            "Ouvrir les modifications",
        ] {
            assert!(actions.contains(&a), "{actions:?}");
        }
    }

    /// `#n`, `!n` ou URL de PR sans espace qui réponde : « Créer un espace depuis #n », dialogue en
    /// mode « Smart » ; texte ordinaire : « Créer l'espace ».
    #[test]
    fn create_from_hash_line() {
        let c = three_spaces();
        for q in ["#9876", "!45", "https://github.com/o/r/pull/9876"] {
            let s = sections(&c, q, &Filter::All, &none(), Mode::Jump).unwrap();
            let create = section(&s, Kind::Create);
            assert_eq!(create.rows[0].label, format!("Créer un espace depuis {q}"));
            assert!(
                matches!(&create.rows[0].target, Target::CreateFrom { query, .. } if query == q),
                "{:?}",
                create.rows[0]
            );
        }
        let s = sections(&c, "zzz-rien", &Filter::All, &none(), Mode::Jump).unwrap();
        assert!(matches!(
            section(&s, Kind::Create).rows[0].target,
            Target::Create { .. }
        ));
        assert!(!item_query("#12a") && !item_query("# 12") && !item_query("https://x.com/a"));
    }
}
