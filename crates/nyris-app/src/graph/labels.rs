//! Étiquettes d'une ligne du graphe : ses références, icône par sorte, la branche locale fondue avec
//! son amont s'il est sur la même ligne, repliées au-delà de `max` ; la PR ouverte d'une branche de tête
//! (J5d), lue dans le cache du démon (`Reviews`), jamais par ligne.

use nyris_protocol::v1::{self, GraphRefKind as K};

use super::cache::Row;
use crate::terminal::hyperlink::display;

/// Étiquettes montrées au plus par ligne ; le reste en « +N ».
pub(crate) const MAX: usize = 3;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Label {
    pub icon: &'static str,
    pub text: String,
    pub bold: bool,
    /// Nom complet d'une branche locale (glissable, cible d'un dépôt).
    pub branch: Option<String>,
    /// PR ouverte dont cette branche est la tête : pastille « #412 » / « !45 ».
    pub review: Option<v1::ReviewSummary>,
}

/// PR ouvertes du dépôt (cache du démon, `ForgeStatus { cached }`, lu à l'ouverture du graphe et sur
/// `GitChanged{review}`) et le distant de l'hébergeur.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Reviews {
    pub remote: String,
    pub open: Vec<v1::ReviewSummary>,
}

impl Reviews {
    /// PR ouverte dont `r` est la branche de tête : `refs/heads/<tête>`, ou `refs/remotes/<distant de
    /// l'hébergeur>/<tête>`. Jamais celle d'un fork : sa tête vit dans un autre dépôt, une branche du même
    /// nom ici n'est pas elle.
    pub(crate) fn of(&self, r: &v1::GraphRef) -> Option<&v1::ReviewSummary> {
        let head = match r.kind() {
            // Une référence d'espace n'a pas de nom de branche (le démon la laisse vide) : la branche
            // locale de la même ligne porte la pastille.
            K::Local => r.name.strip_prefix("refs/heads/")?,
            K::Remote if !self.remote.is_empty() => r
                .name
                .strip_prefix("refs/remotes/")?
                .strip_prefix(self.remote.as_str())?
                .strip_prefix('/')?,
            _ => return None,
        };
        (self.open.iter().filter(|p| crate::review::is_open(p)))
            .find(|p| !p.fork && !p.head_branch.is_empty() && p.head_branch == head)
    }
}

pub(crate) fn icon(kind: K) -> &'static str {
    match kind {
        K::Local => "⎇",
        K::Remote => "☁",
        K::Tag => "◇",
        K::Head => "●",
        K::Stash => "▤",
        K::Workspace => "◆",
    }
}

/// Nom montré de `r` (venu du dépôt) : son libellé, sinon son nom, échappé.
fn shown(r: &v1::GraphRef) -> String {
    display(if r.label.is_empty() {
        &r.name
    } else {
        &r.label
    })
}

/// Libellé lu par le lecteur d'écran de la ligne `r` vue à `now` : « Sujet, auteur, il y a 2 h, branches
/// main et origin/main, fusion de 2 parents ».
pub(crate) fn row_label(r: &Row, table: &[v1::GraphRef], now: i64) -> String {
    let refs: Vec<&v1::GraphRef> = (r.refs.iter())
        .filter_map(|&i| table.get(i as usize))
        .collect();
    let mut out = vec![
        r.subject.clone(),
        r.author.clone(),
        super::relative(now, r.time),
    ];
    let kinds: [(&[K], &str, &str); 5] = [
        (&[K::Local, K::Remote], "branche", "branches"),
        (&[K::Tag], "tag", "tags"),
        (&[K::Stash], "stash", "stashes"),
        (&[K::Workspace], "espace", "espaces"),
        (&[K::Head], "HEAD", "HEAD"),
    ];
    for (of, one, many) in kinds {
        let names: Vec<String> = (refs.iter())
            .filter(|g| of.contains(&g.kind()))
            .map(|g| match g.kind() {
                // Libellé d'un stash : « stash@{0}: sujet » ; le sujet est déjà dit.
                K::Stash => display(&g.name),
                K::Head => String::new(),
                _ => shown(g),
            })
            .collect();
        match names.as_slice() {
            [] => {}
            [_] if of == [K::Head] => out.push(one.into()),
            [name] => out.push(format!("{one} {name}")),
            [rest @ .., last] => out.push(format!("{many} {} et {last}", rest.join(", "))),
        }
    }
    if r.parents.len() >= 2 {
        out.push(format!("fusion de {} parents", r.parents.len()));
    }
    out.join(", ")
}

/// Étiquettes des références `refs` (indices dans `table`) d'une ligne, vue de l'espace `here`, et le
/// nombre de cachées au-delà de `max`. La branche courante de `here` et son espace sont en gras ; une
/// locale dont l'amont est sur la même ligne se fond en « main ⇄ origin/main ».
pub(crate) fn labels(
    refs: &[u32],
    table: &[v1::GraphRef],
    here: &str,
    reviews: &Reviews,
    max: usize,
) -> (Vec<Label>, usize) {
    let on_row: Vec<usize> = (refs.iter().map(|&i| i as usize))
        .filter(|&i| i < table.len())
        .collect();
    let upstream = |r: &v1::GraphRef| {
        let up = (r.upstream as usize).checked_sub(1)?;
        (r.kind() == K::Local && on_row.contains(&up)).then_some(up)
    };
    let merged: Vec<usize> = on_row.iter().filter_map(|&i| upstream(&table[i])).collect();
    let mut out: Vec<Label> = on_row
        .iter()
        .filter(|i| !merged.contains(i))
        .map(|&i| {
            let r = &table[i];
            let text = match upstream(r) {
                Some(up) => format!("{} ⇄ {}", shown(r), shown(&table[up])),
                None => shown(r),
            };
            let review = (reviews.of(r))
                .or_else(|| reviews.of(&table[upstream(r)?]))
                .cloned();
            let mine = !here.is_empty() && r.workspace_id == here;
            Label {
                icon: icon(r.kind()),
                text,
                bold: mine && matches!(r.kind(), K::Local | K::Workspace),
                branch: (r.kind() == K::Local).then(|| r.name.clone()),
                review,
            }
        })
        .collect();
    let hidden = out.len().saturating_sub(max);
    out.truncate(max);
    (out, hidden)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none() -> Reviews {
        Reviews::default()
    }

    fn r(name: &str, kind: K, ws: &str, upstream: u32) -> v1::GraphRef {
        v1::GraphRef {
            name: format!("refs/x/{name}"),
            kind: kind.into(),
            label: name.into(),
            workspace_id: ws.into(),
            upstream,
        }
    }

    #[test]
    fn labels_merge_upstream_and_fold() {
        // 0 main (amont 1, extraite dans `lab`), 1 origin/main, 2 v1, 3 HEAD, 4 stash, 5 lab, 6 feat.
        let table = [
            r("main", K::Local, "lab", 2),
            r("origin/main", K::Remote, "", 0),
            r("v1", K::Tag, "", 0),
            r("HEAD", K::Head, "", 0),
            r("stash@{0}", K::Stash, "", 0),
            r("lab", K::Workspace, "lab", 0),
            r("feat", K::Local, "", 0),
        ];
        let (l, hidden) = labels(&[1, 0], &table, "lab", &none(), MAX);
        assert_eq!(hidden, 0);
        assert_eq!(
            l,
            [Label {
                icon: "⎇",
                text: "main ⇄ origin/main".into(),
                bold: true,
                branch: Some("refs/x/main".into()),
                review: None,
            }]
        );
        let (l, _) = labels(&[0, 1], &table, "api", &none(), MAX);
        assert_eq!(
            (l[0].text.as_str(), l[0].bold),
            ("main ⇄ origin/main", false)
        );
        // Amont absent de la ligne : deux étiquettes.
        let (l, _) = labels(&[0], &table, "lab", &none(), MAX);
        assert_eq!(l[0].text, "main");
        // Six étiquettes : trois, +3 ; l'espace de la vue en gras.
        let (l, hidden) = labels(&[2, 3, 4, 5, 6, 1], &table, "lab", &none(), MAX);
        assert_eq!(hidden, 3);
        let shown: Vec<(&str, &str, bool)> = l
            .iter()
            .map(|l| (l.icon, l.text.as_str(), l.bold))
            .collect();
        assert_eq!(
            shown,
            [
                ("◇", "v1", false),
                ("●", "HEAD", false),
                ("▤", "stash@{0}", false)
            ]
        );
        let (l, _) = labels(&[5, 1], &table, "lab", &none(), MAX);
        assert_eq!((l[0].icon, l[0].bold, l[1].icon), ("◆", true, "☁"));
        // Indice hors de la table : ignoré.
        assert_eq!(labels(&[42], &table, "lab", &none(), MAX), (vec![], 0));
    }

    /// Libellé lu d'une ligne : sujet, auteur, date, références par sorte, fusion.
    #[test]
    fn row_labels() {
        let table = [
            r("main", K::Local, "lab", 2),
            r("origin/main", K::Remote, "", 0),
            r("v1", K::Tag, "", 0),
            // Comme le démon : nom `stash@{0}`, libellé avec le sujet.
            v1::GraphRef {
                name: "stash@{0}".into(),
                label: "stash@{0}: Sur main : wip".into(),
                kind: K::Stash.into(),
                ..Default::default()
            },
            r("lab", K::Workspace, "lab", 0),
            r("feat", K::Local, "", 0),
            r("x\u{202e}y", K::Tag, "", 0),
        ];
        let now = 1_000_000;
        let row = |refs: &[u32], parents: usize, ago: i64| Row {
            subject: "Fusionne feat".into(),
            author: "Ann".into(),
            time: now - ago,
            refs: refs.to_vec(),
            parents: vec![7; parents],
            ..Default::default()
        };
        assert_eq!(
            row_label(&row(&[0, 1], 2, 7_200), &table, now),
            "Fusionne feat, Ann, il y a 2 h, branches main et origin/main, fusion de 2 parents"
        );
        assert_eq!(
            row_label(&row(&[5, 2, 4, 6], 1, 30), &table, now),
            "Fusionne feat, Ann, à l'instant, branche feat, tags v1 et x\\u{202e}y, espace lab"
        );
        assert_eq!(
            row_label(&row(&[3], 1, 300), &table, now),
            "Fusionne feat, Ann, il y a 5 min, stash stash@{0}"
        );
        assert_eq!(
            row_label(&row(&[0, 5, 1, 42], 3, 60), &table, now),
            "Fusionne feat, Ann, il y a 1 min, branches main, feat et origin/main, fusion de 3 parents"
        );
        assert_eq!(
            row_label(&row(&[], 0, 0), &table, now),
            "Fusionne feat, Ann, à l'instant"
        );
    }

    /// Nom de référence venu du dépôt : caractères cachés échappés.
    #[test]
    fn untrusted_ref_escaped() {
        let table = [r("a\u{202e}b\n", K::Tag, "", 0)];
        assert_eq!(
            labels(&[0], &table, "", &none(), MAX).0[0].text,
            "a\\u{202e}b\\u{a}"
        );
    }

    fn pr(number: u32, head: &str, fork: bool) -> v1::ReviewSummary {
        v1::ReviewSummary {
            provider: "github".into(),
            number,
            title: format!("PR {number}"),
            state: "open".into(),
            head_branch: head.into(),
            fork,
            ..Default::default()
        }
    }

    /// Une branche de tête d'une PR ouverte du cache porte sa PR : locale, ou distante du distant de
    /// l'hébergeur ; fondue avec son amont, celle de l'une ou l'autre. Jamais la tête d'un fork (même
    /// nom, autre dépôt), un tag ou un autre distant ; sans PR lue, aucune.
    #[test]
    fn pr_badge_on_head_branch() {
        let r = |name: &str, kind: K, upstream: u32| v1::GraphRef {
            name: name.into(),
            kind: kind.into(),
            upstream,
            ..Default::default()
        };
        let table = [
            r("refs/heads/feat", K::Local, 0),
            r("refs/remotes/origin/topic", K::Remote, 0),
            r("refs/heads/fx", K::Local, 0),
            r("refs/tags/v1", K::Tag, 0),
            r("refs/remotes/upstream/topic", K::Remote, 0),
            r("refs/heads/main", K::Local, 7),
            r("refs/remotes/origin/main", K::Remote, 0),
        ];
        let reviews = Reviews {
            remote: "origin".into(),
            open: vec![
                pr(412, "feat", false),
                pr(9, "topic", false),
                pr(77, "fx", true),
                pr(5, "v1", false),
                pr(3, "main", false),
            ],
        };
        let badge = |refs: &[u32], reviews: &Reviews| {
            let (l, _) = labels(refs, &table, "", reviews, MAX);
            l.iter()
                .map(|l| l.review.as_ref().map(|r| r.number))
                .collect::<Vec<_>>()
        };
        assert_eq!(badge(&[0], &reviews), [Some(412)]);
        assert_eq!(badge(&[1], &reviews), [Some(9)]);
        assert_eq!(badge(&[2, 3, 4], &reviews), [None, None, None]);
        // `main ⇄ origin/main` : une étiquette, la PR de `main`.
        assert_eq!(badge(&[5, 6], &reviews), [Some(3)]);
        assert_eq!(badge(&[0, 1], &none()), [None, None]);
        // GitLab : « !45 ».
        let gitlab = Reviews {
            remote: "origin".into(),
            open: vec![v1::ReviewSummary {
                provider: "gitlab".into(),
                ..pr(45, "feat", false)
            }],
        };
        let (l, _) = labels(&[0], &table, "", &gitlab, MAX);
        assert_eq!(
            l[0].review.as_ref().map(crate::review::number).as_deref(),
            Some("!45")
        );
    }
}
