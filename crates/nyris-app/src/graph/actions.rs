//! Actions du graphe (spec J5 §5.11), partie pure : ce que chaque geste envoie au démon, dans quel espace
//! il s'exécute, ce qui est confirmé d'abord, et les entrées des menus. L'app n'envoie que des sha ou des
//! noms complets (`refs/heads/x`), résolus par le démon dans l'espace qui exécute.

use nyris_protocol::v1::{self, GitRefKind as K, GraphRefKind};

use super::labels::Reviews;
use crate::terminal::hyperlink::display;

/// Mode d'une réinitialisation de la branche courante.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ResetMode {
    Soft,
    Mixed,
    Hard,
}

/// Geste du graphe. `sha` : sha complet de la ligne vue ; `full` : nom complet `refs/…`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum GraphAction {
    CheckoutCommit(String),
    CheckoutRef(String),
    BranchHere {
        sha: String,
        name: String,
    },
    TagHere {
        sha: String,
        name: String,
        message: Option<String>,
    },
    CherryPick(String),
    Revert(String),
    Reset {
        sha: String,
        mode: ResetMode,
    },
    RebaseCurrentOnto(String),
    MergeIntoCurrent(String),
    /// Fusion et rebase d'une autre branche que la courante : le glisser-déposer (T9) les lance.
    MergeInto {
        source: String,
        target_branch: String,
    },
    RebaseOnto {
        branch: String,
        onto: String,
    },
    BranchRename {
        full: String,
        new: String,
    },
    BranchDelete {
        full: String,
        force: bool,
    },
    PushBranch(String),
    TagDelete(String),
    /// Stash par son sha (celui de la ligne vue) : `refs/stash` est partagé par les worktrees.
    StashApply(String),
    StashPop(String),
    StashDrop(String),
    /// « Créer une branche locale qui suit o/x » (`remote_only_branch`) : `refs/remotes/o/x`.
    TrackRemote(String),
}

/// Un espace de l'emplacement du graphe. `branch` : nom complet, `None` si détachée ; `changed` :
/// fichiers suivis modifiés (lus par `git_status_get` pour l'espace qui exécute).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct WsInfo {
    pub id: String,
    pub name: String,
    pub branch: Option<String>,
    pub dirty: bool,
    pub changed: Vec<String>,
}

/// Espaces de l'emplacement : `here` (celui du graphe, s'il vit) et les autres.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ExecCtx {
    pub here: Option<WsInfo>,
    pub others: Vec<WsInfo>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Op {
    Ref(v1::GitRefOp),
    Remote(v1::GitRemoteOp),
}

/// Où et comment un geste s'exécute. `confirm` : « titre\ndescription » demandé d'abord ; `pre` :
/// extraction préalable de la branche d'exécution.
// Un plan vit le temps d'un geste : pas la peine de mettre ses ops en boîte.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Plan {
    Run {
        workspace_id: String,
        pre: Option<v1::GitRefOp>,
        op: Op,
        confirm: Option<String>,
    },
    NeedsStash {
        workspace_id: String,
        then: Box<Plan>,
    },
    Refuse(String),
}

/// Refus d'un geste sans espace de ce dépôt.
pub(crate) const NO_HERE: &str = "Ouvrez un espace de ce dépôt";

/// Fichiers listés au plus dans la confirmation d'une réinitialisation dure.
const LISTED: usize = 10;

fn ref_op(kind: K, name: &str, target: &str) -> v1::GitRefOp {
    v1::GitRefOp {
        kind: kind.into(),
        name: name.into(),
        target: target.into(),
        ..Default::default()
    }
}

/// Sha abrégé montré (7 chiffres).
pub(crate) fn short(sha: &str) -> &str {
    &sha[..sha.len().min(7)]
}

/// Nom montré d'une référence complète : sans `refs/heads/`, `refs/tags/` ni `refs/remotes/`, échappé.
pub(crate) fn shown(full: &str) -> String {
    let name = ["refs/heads/", "refs/tags/", "refs/remotes/"]
        .iter()
        .find_map(|p| full.strip_prefix(p))
        .unwrap_or(full);
    display(name)
}

/// Nom prérempli du dialogue « Renommer » de la branche `full` : vide s'il a des caractères cachés (le
/// champ montrerait le nom brut, réordonné).
pub(crate) fn rename_initial(full: &str) -> String {
    let name = full.strip_prefix("refs/heads/").unwrap_or(full);
    if display(name) == name {
        name.to_owned()
    } else {
        String::new()
    }
}

/// Branche locale qui suit `refs/remotes/<distant>/<b>` : `<b>` ; jamais `HEAD` (symbolique du distant).
// ponytail: le distant est le premier composant ; un distant dont le nom a un `/` se tromperait (lire
// `git remote` si ça arrive).
pub(crate) fn local_of(remote: &str) -> Option<&str> {
    let (_, branch) = remote.strip_prefix("refs/remotes/")?.split_once('/')?;
    (!branch.is_empty() && branch != "HEAD").then_some(branch)
}

/// L'op de `a`, sans espace (posé par l'exécution).
fn op_of(a: &GraphAction) -> Op {
    use GraphAction as A;
    Op::Ref(match a {
        A::CheckoutCommit(sha) => ref_op(K::Checkout, "", sha),
        A::CheckoutRef(full) => ref_op(K::Checkout, full, ""),
        A::BranchHere { sha, name } => ref_op(K::BranchCreate, name, sha),
        A::TagHere { sha, name, message } => v1::GitRefOp {
            message: message.clone().unwrap_or_default(),
            ..ref_op(K::TagCreate, name, sha)
        },
        A::CherryPick(sha) => ref_op(K::CherryPick, "", sha),
        A::Revert(sha) => ref_op(K::Revert, "", sha),
        A::Reset { sha, mode } => {
            let kind = match mode {
                ResetMode::Soft => K::ResetSoft,
                ResetMode::Mixed => K::ResetMixed,
                ResetMode::Hard => K::ResetHard,
            };
            ref_op(kind, "", sha)
        }
        A::RebaseCurrentOnto(onto) | A::RebaseOnto { onto, .. } => ref_op(K::Rebase, "", onto),
        A::MergeIntoCurrent(source) | A::MergeInto { source, .. } => ref_op(K::Merge, "", source),
        A::BranchRename { full, new } => v1::GitRefOp {
            new_name: new.clone(),
            ..ref_op(K::BranchRename, full, "")
        },
        A::BranchDelete { full, force } => v1::GitRefOp {
            force: *force,
            ..ref_op(K::BranchDelete, full, "")
        },
        A::PushBranch(_) => {
            return Op::Remote(v1::GitRemoteOp {
                kind: v1::GitRemoteKind::Push.into(),
                ..Default::default()
            });
        }
        A::TagDelete(full) => ref_op(K::TagDelete, full, ""),
        A::StashApply(sha) => ref_op(K::StashApply, "", sha),
        A::StashPop(sha) => ref_op(K::StashPop, "", sha),
        A::StashDrop(sha) => ref_op(K::StashDrop, "", sha),
        A::TrackRemote(full) => v1::GitRefOp {
            checkout: true,
            ..ref_op(K::BranchCreate, local_of(full).unwrap_or_default(), full)
        },
    })
}

/// Branche d'exécution d'une fusion, d'un rebase ou d'une poussée vers une autre branche que la courante.
fn executing_branch(a: &GraphAction) -> Option<&str> {
    match a {
        GraphAction::MergeInto { target_branch, .. } => Some(target_branch),
        GraphAction::RebaseOnto { branch, .. } => Some(branch),
        GraphAction::PushBranch(branch) => Some(branch),
        _ => None,
    }
}

/// Espace où `full` est extraite (`here` d'abord).
fn checked_out<'a>(full: &str, ctx: &'a ExecCtx) -> Option<&'a WsInfo> {
    (ctx.here.iter().chain(&ctx.others)).find(|w| w.branch.as_deref() == Some(full))
}

/// « titre\ndescription » demandé avant `a` dans `here` ; `None` : rien à confirmer.
fn confirm_of(a: &GraphAction, here: &WsInfo) -> Option<String> {
    use GraphAction as A;
    let current = || here.branch.as_deref().map_or_else(|| "HEAD".into(), shown);
    Some(match a {
        A::CheckoutCommit(sha) => format!("Extraire {} (HEAD détachée) ?", short(sha)),
        A::CheckoutRef(full) if full.starts_with("refs/tags/") => {
            format!("Extraire {} (HEAD détachée) ?", shown(full))
        }
        A::Reset { sha, mode } => {
            let word = match mode {
                ResetMode::Soft => "douce",
                ResetMode::Mixed => "mixte",
                ResetMode::Hard => "dure",
            };
            let mut text = format!("Réinitialiser {} sur {} ({word}) ?", current(), short(sha));
            if *mode == ResetMode::Hard {
                for path in here.changed.iter().take(LISTED) {
                    text.push('\n');
                    text.push_str(&display(path));
                }
                match here.changed.len().saturating_sub(LISTED) {
                    0 => {}
                    1 => text.push_str("\net 1 autre"),
                    n => text.push_str(&format!("\net {n} autres")),
                }
            }
            text
        }
        A::BranchDelete { full, force: false } => {
            format!("Supprimer la branche {} ?\nOn peut annuler.", shown(full))
        }
        A::BranchDelete { full, force: true } => format!(
            "{} n'est pas fusionnée : la supprimer quand même ?\nOn peut annuler.",
            shown(full)
        ),
        A::StashDrop(sha) => format!("Supprimer le stash {} ?\nOn peut annuler.", short(sha)),
        _ => return None,
    })
}

/// Plan de `a` (pur, spec §5.11) : la branche courante, les stashes et les créations dans `here` ; une
/// fusion, un rebase ou une poussée vers une branche extraite dans un espace, là ; extraite nulle part,
/// extraite d'abord dans `here` (confirmé ; `here` sale : remiser d'abord).
pub(crate) fn plan(a: &GraphAction, ctx: &ExecCtx) -> Plan {
    let op = op_of(a);
    if let Some(branch) = executing_branch(a) {
        if let Some(w) = checked_out(branch, ctx) {
            return Plan::Run {
                workspace_id: w.id.clone(),
                pre: None,
                op,
                confirm: None,
            };
        }
        let Some(here) = &ctx.here else {
            return Plan::Refuse(NO_HERE.into());
        };
        if matches!(a, GraphAction::PushBranch(_)) {
            // Masquée (`hidden`) : jamais proposée.
            return Plan::Refuse(format!("{} n'est extraite nulle part", shown(branch)));
        }
        let run = Plan::Run {
            workspace_id: here.id.clone(),
            pre: Some(ref_op(K::Checkout, branch, "")),
            op,
            confirm: Some(format!(
                "Extraire {} dans {} ?",
                shown(branch),
                display(&here.name)
            )),
        };
        return if here.dirty {
            Plan::NeedsStash {
                workspace_id: here.id.clone(),
                then: Box::new(run),
            }
        } else {
            run
        };
    }
    let Some(here) = &ctx.here else {
        return Plan::Refuse(NO_HERE.into());
    };
    Plan::Run {
        workspace_id: here.id.clone(),
        pre: None,
        op,
        confirm: confirm_of(a, here),
    }
}

/// `PushBranch` d'une branche extraite nulle part : l'entrée est masquée (décision 10).
pub(crate) fn hidden(a: &GraphAction, ctx: &ExecCtx) -> bool {
    matches!(a, GraphAction::PushBranch(b) if checked_out(b, ctx).is_none())
}

/// Geste d'une entrée de menu : une action, ou ce qui la précède (un nom à demander, un dialogue).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Act {
    Do(GraphAction),
    /// Nom d'une branche à créer sur ce sha.
    NameBranch(String),
    /// Nom (et message, annoté) d'un tag à créer sur ce sha.
    NameTag(String),
    /// Nouveau nom de cette branche (nom complet).
    Rename(String),
    /// Dialogue « Nouvel espace », base = ce sha.
    NewSpace(String),
    CopySha(String),
    CopyMessage(String),
    /// Montrer cet espace (comme un clic sur son badge).
    Activate(String),
    /// Diff combiné de ce commit (un stash) contre son premier parent, en onglet.
    Diff(String),
    /// Page de la PR (vue `review`) : numéro, titre (celui de l'onglet).
    OpenReview(u32, String),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Entry {
    Item(String, Act),
    Sub(String, Vec<Entry>),
}

fn item(label: &str, act: Act) -> Entry {
    Entry::Item(label.into(), act)
}

/// Entrées d'une étiquette (spec §5.11) ; `sha` : la ligne qui la porte. Branche de tête d'une PR ouverte
/// (cache, `reviews`) : « Ouvrir la PR #412 » (« la MR !45 ») en premier.
fn label_entries(r: &v1::GraphRef, sha: &str, ctx: &ExecCtx, reviews: &Reviews) -> Vec<Entry> {
    let mut entries: Vec<Entry> = (reviews.of(r).into_iter())
        .map(|p| {
            let label = format!(
                "Ouvrir la {} {}",
                crate::review::kind(&p.provider),
                crate::review::number(p)
            );
            item(&label, Act::OpenReview(p.number, p.title.clone()))
        })
        .collect();
    entries.extend(ref_entries(r, sha, ctx));
    entries
}

fn ref_entries(r: &v1::GraphRef, sha: &str, ctx: &ExecCtx) -> Vec<Entry> {
    use GraphAction as A;
    let full = || r.name.clone();
    match r.kind() {
        GraphRefKind::Local => {
            let mut entries = vec![
                item("Extraire", Act::Do(A::CheckoutRef(full()))),
                item("Renommer", Act::Rename(full())),
                item(
                    "Supprimer",
                    Act::Do(A::BranchDelete {
                        full: full(),
                        force: false,
                    }),
                ),
            ];
            let push = A::PushBranch(full());
            if !hidden(&push, ctx) {
                entries.push(item("Pousser", Act::Do(push)));
            }
            entries
        }
        GraphRefKind::Remote if local_of(&r.name).is_some() => vec![item(
            &format!("Créer une branche locale qui suit {}", shown(&r.name)),
            Act::Do(A::TrackRemote(full())),
        )],
        GraphRefKind::Tag => vec![
            item("Extraire", Act::Do(A::CheckoutRef(full()))),
            item("Supprimer", Act::Do(A::TagDelete(full()))),
        ],
        GraphRefKind::Stash => {
            let mut entries = vec![
                item("Appliquer", Act::Do(A::StashApply(sha.into()))),
                item("Restaurer", Act::Do(A::StashPop(sha.into()))),
            ];
            // Supprimer : le démon ne retire que la tête (et le vérifie par le sha).
            if r.name == "stash@{0}" {
                entries.push(item("Supprimer", Act::Do(A::StashDrop(sha.into()))));
            }
            entries.push(item("Voir le diff", Act::Diff(sha.into())));
            entries
        }
        GraphRefKind::Workspace if !r.workspace_id.is_empty() => {
            vec![item(
                "Activer l'espace",
                Act::Activate(r.workspace_id.clone()),
            )]
        }
        _ => Vec::new(),
    }
}

/// Menu de la ligne `sha` (clic droit, Maj-F10, touche menu) qui porte les références `refs` : les
/// entrées du commit dans l'ordre de la spec §5.11, puis un sous-menu par étiquette. Une ligne de stash :
/// les entrées du stash seules. « Comparer avec la copie de travail » est masqué (`DiffSource` n'a pas de
/// source « sha contre le worktree », spec §5.1).
pub(crate) fn row_menu(
    sha: &str,
    refs: &[&v1::GraphRef],
    ctx: &ExecCtx,
    reviews: &Reviews,
) -> Vec<Entry> {
    use GraphAction as A;
    if let Some(stash) = refs.iter().find(|r| r.kind() == GraphRefKind::Stash) {
        return ref_entries(stash, sha, ctx);
    }
    let s = || sha.to_owned();
    let reset = |mode| Act::Do(A::Reset { sha: s(), mode });
    let mut entries = vec![
        item("Extraire", Act::Do(A::CheckoutCommit(s()))),
        item("Créer une branche ici", Act::NameBranch(s())),
        item("Créer un tag", Act::NameTag(s())),
        item("Cherry-pick", Act::Do(A::CherryPick(s()))),
        item("Revert", Act::Do(A::Revert(s()))),
        Entry::Sub(
            "Réinitialiser la branche courante ici".into(),
            vec![
                item("Douce", reset(ResetMode::Soft)),
                item("Mixte", reset(ResetMode::Mixed)),
                item("Dure", reset(ResetMode::Hard)),
            ],
        ),
        item(
            "Rebaser la branche courante ici",
            Act::Do(A::RebaseCurrentOnto(s())),
        ),
        item(
            "Fusionner dans la branche courante",
            Act::Do(A::MergeIntoCurrent(s())),
        ),
        item("Créer un espace ici", Act::NewSpace(s())),
        item("Copier le sha", Act::CopySha(s())),
        item("Copier le message", Act::CopyMessage(s())),
    ];
    for r in refs {
        let sub = label_entries(r, sha, ctx, reviews);
        if !sub.is_empty() {
            let name = if r.label.is_empty() {
                shown(&r.name)
            } else {
                display(&r.label)
            };
            entries.push(Entry::Sub(
                format!("{} {name}", super::labels::icon(r.kind())),
                sub,
            ));
        }
    }
    entries
}

/// Libellés de `entries`, un sous-menu en « Parent › Entrée ».
#[cfg(test)]
pub(crate) fn flat(entries: &[Entry]) -> Vec<String> {
    entries
        .iter()
        .flat_map(|e| match e {
            Entry::Item(label, _) => vec![label.clone()],
            Entry::Sub(label, sub) => flat(sub)
                .into_iter()
                .map(|s| format!("{label} › {s}"))
                .collect(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA: &str = "a1b2c3d4e5f6a7b8c9d0a1b2c3d4e5f6a7b8c9d0";

    fn ws(id: &str, branch: Option<&str>, dirty: bool) -> WsInfo {
        WsInfo {
            id: id.into(),
            name: format!("Espace {id}"),
            branch: branch.map(Into::into),
            dirty,
            changed: Vec::new(),
        }
    }

    fn ref_op(kind: K, name: &str, target: &str) -> v1::GitRefOp {
        v1::GitRefOp {
            kind: kind.into(),
            name: name.into(),
            target: target.into(),
            ..Default::default()
        }
    }

    /// Où s'exécute chaque geste (spec §5.11) : la branche d'exécution extraite ailleurs, là ; extraite
    /// nulle part, extraite d'abord dans `here` (confirmé), ou `here` sale à remiser ; sans `here`, refusé.
    #[test]
    fn executor_rules() {
        let here = ws("lab", Some("refs/heads/main"), false);
        let other = ws("mr", Some("refs/heads/b"), true);
        let ctx = ExecCtx {
            here: Some(here.clone()),
            others: vec![other],
        };
        let merge = |b: &str| GraphAction::MergeInto {
            source: SHA.into(),
            target_branch: b.into(),
        };
        // Extraite dans un autre espace : là, sans extraction préalable (même s'il est sale : git juge).
        assert_eq!(
            plan(&merge("refs/heads/b"), &ctx),
            Plan::Run {
                workspace_id: "mr".into(),
                pre: None,
                op: Op::Ref(ref_op(K::Merge, "", SHA)),
                confirm: None,
            }
        );
        // Extraite nulle part, `here` propre : extraite d'abord dans `here`, confirmé.
        let run = Plan::Run {
            workspace_id: "lab".into(),
            pre: Some(ref_op(K::Checkout, "refs/heads/c", "")),
            op: Op::Ref(ref_op(K::Merge, "", SHA)),
            confirm: Some("Extraire c dans Espace lab ?".into()),
        };
        assert_eq!(plan(&merge("refs/heads/c"), &ctx), run);
        // `here` sale : remiser d'abord, puis la même suite.
        let dirty = ExecCtx {
            here: Some(ws("lab", Some("refs/heads/main"), true)),
            ..ctx.clone()
        };
        assert_eq!(
            plan(&merge("refs/heads/c"), &dirty),
            Plan::NeedsStash {
                workspace_id: "lab".into(),
                then: Box::new(run),
            }
        );
        // Rebaser une branche extraite ailleurs : là.
        let rebase = GraphAction::RebaseOnto {
            branch: "refs/heads/b".into(),
            onto: SHA.into(),
        };
        assert!(matches!(
            plan(&rebase, &ctx),
            Plan::Run { workspace_id, pre: None, .. } if workspace_id == "mr"
        ));
        // Cherry-pick (branche courante) sans `here` : refusé.
        let alone = ExecCtx {
            here: None,
            others: ctx.others.clone(),
        };
        assert_eq!(
            plan(&GraphAction::CherryPick(SHA.into()), &alone),
            Plan::Refuse(NO_HERE.into())
        );
        assert!(matches!(
            plan(&GraphAction::CherryPick(SHA.into()), &ctx),
            Plan::Run { workspace_id, pre: None, confirm: None, .. } if workspace_id == "lab"
        ));
        // Pousser une branche extraite nulle part : masqué ; extraite : poussée depuis son espace.
        assert!(hidden(
            &GraphAction::PushBranch("refs/heads/c".into()),
            &ctx
        ));
        assert!(!hidden(
            &GraphAction::PushBranch("refs/heads/b".into()),
            &ctx
        ));
        assert_eq!(
            plan(&GraphAction::PushBranch("refs/heads/b".into()), &ctx),
            Plan::Run {
                workspace_id: "mr".into(),
                pre: None,
                op: Op::Remote(v1::GitRemoteOp {
                    kind: v1::GitRemoteKind::Push.into(),
                    ..Default::default()
                }),
                confirm: None,
            }
        );
        // Extraire un commit : détachée, confirmé.
        let Plan::Run { confirm, .. } = plan(&GraphAction::CheckoutCommit(SHA.into()), &ctx) else {
            panic!("exécuté dans here");
        };
        assert_eq!(
            confirm.as_deref(),
            Some("Extraire a1b2c3d (HEAD détachée) ?")
        );
    }

    /// Réinitialisation dure : confirmation qui liste les fichiers modifiés (10, puis « et N autres »),
    /// sans caractère caché ; douce et mixte : une phrase.
    #[test]
    fn hard_reset_confirmation_lists_files() {
        let mut here = ws("lab", Some("refs/heads/main"), true);
        here.changed = (0..12).map(|i| format!("f{i}.rs")).collect();
        here.changed[0] = "a\u{202e}.rs".into();
        let ctx = ExecCtx {
            here: Some(here),
            others: Vec::new(),
        };
        let reset = |mode| GraphAction::Reset {
            sha: SHA.into(),
            mode,
        };
        let Plan::Run { confirm, op, .. } = plan(&reset(ResetMode::Hard), &ctx) else {
            panic!("exécuté dans here");
        };
        assert_eq!(op, Op::Ref(ref_op(K::ResetHard, "", SHA)));
        let confirm = confirm.unwrap();
        let lines: Vec<&str> = confirm.lines().collect();
        assert_eq!(lines[0], "Réinitialiser main sur a1b2c3d (dure) ?");
        assert_eq!(lines[1], "a\\u{202e}.rs");
        assert_eq!(lines.len(), 1 + 10 + 1);
        assert_eq!(lines[11], "et 2 autres");
        for (mode, word) in [(ResetMode::Soft, "douce"), (ResetMode::Mixed, "mixte")] {
            let Plan::Run { confirm, .. } = plan(&reset(mode), &ctx) else {
                panic!("exécuté dans here");
            };
            assert_eq!(
                confirm.as_deref(),
                Some(format!("Réinitialiser main sur a1b2c3d ({word}) ?").as_str())
            );
        }
    }

    /// Noms et libellés du dépôt (message d'un stash compris) passés par `display()` : aucun
    /// caractère caché brut dans le menu ni dans une confirmation.
    #[test]
    fn menu_escapes_repo_strings() {
        let gref = |name: &str, kind: GraphRefKind, label: &str| v1::GraphRef {
            name: name.into(),
            kind: kind as i32,
            label: label.into(),
            ..Default::default()
        };
        let ctx = ExecCtx {
            here: Some(ws("lab", Some("refs/heads/main"), false)),
            others: Vec::new(),
        };
        let refs = [
            gref("refs/heads/a\u{202e}b", GraphRefKind::Local, ""),
            gref("refs/remotes/origin/c\u{2066}d", GraphRefKind::Remote, ""),
            gref("refs/tags/v\u{200f}1", GraphRefKind::Tag, ""),
        ];
        // PR ouverte de la branche à caractères cachés : son entrée ne montre que son numéro.
        let none = Reviews {
            remote: "origin".into(),
            open: vec![v1::ReviewSummary {
                number: 1,
                head_branch: "a\u{202e}b".into(),
                title: "t\u{202e}x".into(),
                state: "open".into(),
                ..Default::default()
            }],
        };
        let entries = row_menu(SHA, &refs.iter().collect::<Vec<_>>(), &ctx, &none);
        assert!(
            flat(&entries)
                .iter()
                .any(|e| e.ends_with("› Ouvrir la PR #1"))
        );
        let stash = gref(
            "stash@{0}",
            GraphRefKind::Stash,
            "stash@{0}: On main: x\u{202e}y",
        );
        let stashed = row_menu(SHA, &[&stash], &ctx, &none);
        let delete = GraphAction::BranchDelete {
            full: "refs/heads/a\u{202e}b".into(),
            force: true,
        };
        let Plan::Run { confirm, .. } = plan(&delete, &ctx) else {
            panic!("suppression refusée");
        };
        let hidden = ['\u{202e}', '\u{2066}', '\u{200f}'];
        for text in flat(&entries)
            .into_iter()
            .chain(flat(&stashed))
            .chain(confirm)
        {
            assert!(!text.contains(hidden), "caractère caché brut : {text:?}");
        }
    }

    /// « Renommer » préremplit le nom court ; un nom à caractères cachés : champ vide (le champ ne
    /// montre jamais le nom brut réordonné).
    #[test]
    fn rename_prefill_escaped() {
        assert_eq!(rename_initial("refs/heads/feat/x"), "feat/x");
        assert_eq!(rename_initial("refs/heads/a\u{202e}b"), "");
    }

    /// Branche de tête d'une PR ouverte du cache (locale, ou distante du distant de l'hébergeur) : « Ouvrir
    /// la PR #412 » en tête de son sous-menu, vers la page de la PR ; GitLab : « Ouvrir la MR !45 ». Tête
    /// d'un fork, ou aucune PR lue : rien.
    #[test]
    fn review_entry_on_head_branch() {
        let ctx = ExecCtx::default();
        let gref = |name: &str, kind: GraphRefKind| v1::GraphRef {
            name: name.into(),
            kind: kind as i32,
            ..Default::default()
        };
        let pr = |provider: &str, number: u32, head: &str, fork: bool| v1::ReviewSummary {
            provider: provider.into(),
            number,
            title: format!("PR {number}"),
            state: "open".into(),
            head_branch: head.into(),
            fork,
            ..Default::default()
        };
        let reviews = Reviews {
            remote: "origin".into(),
            open: vec![
                pr("github", 412, "feat", false),
                pr("github", 9, "topic", false),
                pr("github", 77, "fx", true),
            ],
        };
        let (feat, topic, fx) = (
            gref("refs/heads/feat", GraphRefKind::Local),
            gref("refs/remotes/origin/topic", GraphRefKind::Remote),
            gref("refs/heads/fx", GraphRefKind::Local),
        );
        let entries = row_menu(SHA, &[&feat, &topic, &fx], &ctx, &reviews);
        let flat = flat(&entries);
        assert!(
            flat.contains(&"⎇ feat › Ouvrir la PR #412".to_owned()),
            "{flat:?}"
        );
        assert!(
            flat.contains(&"☁ origin/topic › Ouvrir la PR #9".to_owned()),
            "{flat:?}"
        );
        assert!(!flat.iter().any(|e| e.contains("#77")), "{flat:?}");
        let Some(Entry::Sub(_, sub)) = entries
            .iter()
            .find(|e| matches!(e, Entry::Sub(l, _) if l == "⎇ feat"))
        else {
            panic!("{flat:?}");
        };
        assert_eq!(
            sub[0],
            Entry::Item(
                "Ouvrir la PR #412".into(),
                Act::OpenReview(412, "PR 412".into())
            )
        );
        let gitlab = Reviews {
            remote: "origin".into(),
            open: vec![pr("gitlab", 45, "feat", false)],
        };
        let flat_gl = super::flat(&row_menu(SHA, &[&feat], &ctx, &gitlab));
        assert!(
            flat_gl.contains(&"⎇ feat › Ouvrir la MR !45".to_owned()),
            "{flat_gl:?}"
        );
        let none = super::flat(&row_menu(SHA, &[&feat], &ctx, &Reviews::default()));
        assert!(!none.iter().any(|e| e.contains("Ouvrir la")), "{none:?}");
    }

    /// `origin/HEAD` (symbolique) : aucune entrée « suit » ; `origin/x` en a une.
    #[test]
    fn remote_head_not_tracked() {
        let ctx = ExecCtx::default();
        let remote = |name: &str| v1::GraphRef {
            name: name.into(),
            kind: GraphRefKind::Remote as i32,
            ..Default::default()
        };
        let (head, x) = (
            remote("refs/remotes/origin/HEAD"),
            remote("refs/remotes/origin/x"),
        );
        let entries = flat(&row_menu(SHA, &[&head, &x], &ctx, &Reviews::default()));
        assert!(
            !entries.iter().any(|e| e.contains("origin/HEAD")),
            "{entries:?}"
        );
        assert!(
            entries.iter().any(|e| e.ends_with("qui suit origin/x")),
            "{entries:?}"
        );
    }

    /// Les ops portent des noms complets ou des sha, jamais un nom relatif ; une création porte le nom
    /// tapé (le démon ne normalise pas une création) ; un stash, son sha.
    #[test]
    fn ops_use_full_names() {
        let ctx = ExecCtx {
            here: Some(ws("lab", Some("refs/heads/main"), false)),
            others: Vec::new(),
        };
        let op = |a: GraphAction| match plan(&a, &ctx) {
            Plan::Run { op: Op::Ref(r), .. } => r,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            op(GraphAction::CheckoutRef("refs/remotes/origin/x".into())),
            ref_op(K::Checkout, "refs/remotes/origin/x", "")
        );
        assert_eq!(
            op(GraphAction::BranchDelete {
                full: "refs/heads/x".into(),
                force: true
            }),
            v1::GitRefOp {
                force: true,
                ..ref_op(K::BranchDelete, "refs/heads/x", "")
            }
        );
        assert_eq!(
            op(GraphAction::BranchHere {
                sha: SHA.into(),
                name: "x".into()
            }),
            ref_op(K::BranchCreate, "x", SHA)
        );
        assert_eq!(
            op(GraphAction::TagHere {
                sha: SHA.into(),
                name: "v1".into(),
                message: Some("Version 1".into())
            }),
            v1::GitRefOp {
                message: "Version 1".into(),
                ..ref_op(K::TagCreate, "v1", SHA)
            }
        );
        assert_eq!(
            op(GraphAction::TrackRemote(
                "refs/remotes/origin/feat/x".into()
            )),
            v1::GitRefOp {
                checkout: true,
                ..ref_op(K::BranchCreate, "feat/x", "refs/remotes/origin/feat/x")
            }
        );
        assert_eq!(
            op(GraphAction::StashDrop(SHA.into())),
            ref_op(K::StashDrop, "", SHA)
        );
        assert_eq!(
            op(GraphAction::BranchRename {
                full: "refs/heads/x".into(),
                new: "y".into()
            }),
            v1::GitRefOp {
                new_name: "y".into(),
                ..ref_op(K::BranchRename, "refs/heads/x", "")
            }
        );
    }
}
