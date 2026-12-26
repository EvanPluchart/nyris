//! Étiquettes d'une ligne du graphe : ses références, icône par sorte, la branche locale fondue avec
//! son amont s'il est sur la même ligne, repliées au-delà de `max`.

use nyris_protocol::v1::{self, GraphRefKind as K};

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

/// Étiquettes des références `refs` (indices dans `table`) d'une ligne, vue de l'espace `here`, et le
/// nombre de cachées au-delà de `max`. La branche courante de `here` et son espace sont en gras ; une
/// locale dont l'amont est sur la même ligne se fond en « main ⇄ origin/main ».
pub(crate) fn labels(
    refs: &[u32],
    table: &[v1::GraphRef],
    here: &str,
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
            let mine = !here.is_empty() && r.workspace_id == here;
            Label {
                icon: icon(r.kind()),
                text,
                bold: mine && matches!(r.kind(), K::Local | K::Workspace),
                branch: (r.kind() == K::Local).then(|| r.name.clone()),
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
        let (l, hidden) = labels(&[1, 0], &table, "lab", MAX);
        assert_eq!(hidden, 0);
        assert_eq!(
            l,
            [Label {
                icon: "⎇",
                text: "main ⇄ origin/main".into(),
                bold: true,
                branch: Some("refs/x/main".into()),
            }]
        );
        let (l, _) = labels(&[0, 1], &table, "api", MAX);
        assert_eq!(
            (l[0].text.as_str(), l[0].bold),
            ("main ⇄ origin/main", false)
        );
        // Amont absent de la ligne : deux étiquettes.
        let (l, _) = labels(&[0], &table, "lab", MAX);
        assert_eq!(l[0].text, "main");
        // Six étiquettes : trois, +3 ; l'espace de la vue en gras.
        let (l, hidden) = labels(&[2, 3, 4, 5, 6, 1], &table, "lab", MAX);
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
        let (l, _) = labels(&[5, 1], &table, "lab", MAX);
        assert_eq!((l[0].icon, l[0].bold, l[1].icon), ("◆", true, "☁"));
        // Indice hors de la table : ignoré.
        assert_eq!(labels(&[42], &table, "lab", MAX), (vec![], 0));
    }

    /// Nom de référence venu du dépôt : caractères cachés échappés.
    #[test]
    fn untrusted_ref_escaped() {
        let table = [r("a\u{202e}b\n", K::Tag, "", 0)];
        assert_eq!(labels(&[0], &table, "", MAX).0[0].text, "a\\u{202e}b\\u{a}");
    }
}
