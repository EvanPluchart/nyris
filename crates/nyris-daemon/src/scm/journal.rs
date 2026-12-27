//! Journal des opérations git lancées depuis Nyris (spec §5.12) : HEAD et chaque référence touchée avant
//! et après, instantané des chemins réécrits ; 20 lignes par espace (`git_undo`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use nyris_protocol::v1;

use super::admission::Queue;
use super::config::Neutral;
use super::exec::{GitCmd, Kind};
use super::snapshot::{self, PathSnap};
use crate::db::{RefMove, UndoRow, now_ms};
use crate::projects::discovery::db_err;
use crate::projects::err;
use crate::projects::git::GIT_TIMEOUT;
use crate::projects::operations::OpCtx;

// Sortes d'opération, une par ligne du tableau de la spec §5.12 (report C14 : tâche 8, J5e T5).
pub(crate) const OP_COMMIT: &str = "commit";
pub(crate) const OP_AMEND: &str = "amend";
pub(crate) const OP_DISCARD: &str = "discard";
pub(crate) const OP_CHECKOUT: &str = "checkout";
pub(crate) const OP_BRANCH_CREATE: &str = "branch_create";
pub(crate) const OP_BRANCH_DELETE: &str = "branch_delete";
pub(crate) const OP_BRANCH_RENAME: &str = "branch_rename";
pub(crate) const OP_TAG_CREATE: &str = "tag_create";
pub(crate) const OP_TAG_DELETE: &str = "tag_delete";
pub(crate) const OP_STASH_PUSH: &str = "stash_push";
pub(crate) const OP_STASH_APPLY: &str = "stash_apply";
pub(crate) const OP_STASH_POP: &str = "stash_pop";
pub(crate) const OP_STASH_DROP: &str = "stash_drop";
pub(crate) const OP_RESET: &str = "reset";
pub(crate) const OP_RESET_HARD: &str = "reset_hard";
/// Mixte : l'index revient avec HEAD ; l'annuler est un `reset --mixed`, jamais `--keep` (qui refuse).
pub(crate) const OP_RESET_MIXED: &str = "reset_mixed";
pub(crate) const OP_MERGE: &str = "merge";
pub(crate) const OP_REBASE: &str = "rebase";
pub(crate) const OP_CHERRY_PICK: &str = "cherry_pick";
pub(crate) const OP_REVERT: &str = "revert";
pub(crate) const OP_PULL: &str = "pull";
pub(crate) const OP_UNDO: &str = "undo";

/// Pseudo-référence de `HEAD` dans `refs` : son nom symbolique (`refs/heads/x`), ou son sha détaché.
pub(crate) const HEAD: &str = "HEAD";

/// Libellé affiché d'une opération `op` ; `detail` : sujet, branche, tag, sha, nombre de fichiers ou mode.
pub(crate) fn label(op: &str, detail: &str) -> String {
    let sha7: String = detail.chars().take(7).collect();
    match op {
        OP_COMMIT => format!("Commit « {detail} »"),
        OP_AMEND => "Modification du dernier commit".into(),
        OP_DISCARD if detail == "1" => "Abandon de 1 fichier".into(),
        OP_DISCARD => format!("Abandon de {detail} fichiers"),
        OP_CHECKOUT => format!("Extraction de {detail}"),
        OP_BRANCH_CREATE => format!("Branche {detail} créée"),
        OP_BRANCH_DELETE => format!("Branche {detail} supprimée"),
        OP_BRANCH_RENAME => format!("Branche {detail} renommée"),
        OP_TAG_CREATE => format!("Tag {detail} créé"),
        OP_TAG_DELETE => format!("Tag {detail} supprimé"),
        OP_STASH_PUSH => "Remisage".into(),
        OP_STASH_APPLY => "Application du stash".into(),
        OP_STASH_POP => "Restauration du stash".into(),
        OP_STASH_DROP => "Stash supprimé".into(),
        OP_RESET => format!("Réinitialisation ({detail})"),
        OP_RESET_HARD => "Réinitialisation (hard)".into(),
        OP_RESET_MIXED => "Réinitialisation (mixed)".into(),
        OP_MERGE => format!("Fusion de {detail}"),
        OP_REBASE => format!("Rebase sur {detail}"),
        OP_CHERRY_PICK => format!("Cherry-pick de {sha7}"),
        OP_REVERT => format!("Revert de {sha7}"),
        OP_PULL => "Tirer".into(),
        OP_UNDO => "Annulation".into(),
        _ => detail.into(),
    }
}

/// Nom complet de référence sûr à passer à git : `refs/…`, aucun composant vide ni commençant par `-` (un
/// `refs/heads/-Cmain` du dépôt deviendrait une option), aucun caractère de motif ni de contrôle.
pub(crate) fn ref_ok(name: &str) -> bool {
    name.starts_with("refs/")
        && !name.contains(['\0', '\n', '\r', '*', '?', '[', ' '])
        && name
            .split('/')
            .all(|c| !c.is_empty() && !c.starts_with('-'))
}

/// Valeurs actuelles de HEAD (sha, `None` sans commit) et des références `names` (`HEAD` : nom
/// symbolique ou sha ; une autre, `refs/…` sans déréférencer : un tag annoté rend son objet tag).
pub(crate) async fn values(
    ws: &Path,
    names: &[String],
    neutral: &Neutral,
) -> Result<(Option<String>, HashMap<String, Option<String>>), v1::Error> {
    if let Some(bad) = names.iter().find(|n| *n != HEAD && !ref_ok(n)) {
        return Err(err("invalid_argument", format!("invalid ref {bad:?}")));
    }
    let read = |args: &[&str]| {
        let mut cmd = GitCmd::new(ws, Queue::Interactive, Kind::Read(GIT_TIMEOUT), args);
        neutral.apply(&mut cmd);
        cmd.run(None, |_| {})
    };
    let text = |out: std::process::Output| String::from_utf8_lossy(&out.stdout).trim().to_owned();
    // Code 1 : HEAD détaché (une autre panne retombe sur le `rev-parse` qui suit, qui la rend).
    let symbolic = read(&["symbolic-ref", "-q", "HEAD"]).await.ok().map(text);
    if let Some(bad) = symbolic.as_ref().filter(|s| !ref_ok(s)) {
        return Err(err(
            "invalid_argument",
            format!("invalid HEAD target {bad:?}"),
        ));
    }
    let mut wanted: Vec<&str> = names
        .iter()
        .map(String::as_str)
        .filter(|n| *n != HEAD)
        .collect();
    wanted.extend(symbolic.as_deref());
    let mut found: HashMap<String, String> = HashMap::new();
    if !wanted.is_empty() {
        let mut args = vec!["for-each-ref", "--format=%(refname)%00%(objectname)"];
        args.extend(&wanted);
        let out = read(&args).await?;
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if let Some((name, sha)) = line.split_once('\0') {
                found.insert(name.to_owned(), sha.to_owned());
            }
        }
    }
    let head = match &symbolic {
        Some(target) => found.get(target).cloned(),
        None => Some(text(read(&["rev-parse", "--verify", "HEAD"]).await?)),
    };
    let refs = names
        .iter()
        .map(|n| {
            let v = if n == HEAD {
                symbolic.clone().or_else(|| head.clone())
            } else {
                found.get(n).cloned()
            };
            (n.clone(), v)
        })
        .collect();
    Ok((head, refs))
}

/// Une opération journalisée, valeurs d'avant notées.
pub(crate) struct Pending {
    ws: PathBuf,
    ws_id: String,
    op: String,
    label: String,
    refs: Vec<RefMove>,
    head_before: Option<String>,
    snapshot: Vec<PathSnap>,
    neutral: Neutral,
}

/// Avant l'écriture `op` de l'espace `ws_id` (dossier `ws`) : HEAD et chaque référence de `refs` (noms
/// complets, ou `HEAD` pour son nom symbolique). `neutral` : celle du geste (`Gesture::writes`).
pub(crate) async fn begin(
    ws: &Path,
    ws_id: &str,
    op: &str,
    label: String,
    refs: &[&str],
    neutral: &Neutral,
) -> Result<Pending, v1::Error> {
    let names: Vec<String> = refs.iter().map(|r| (*r).to_owned()).collect();
    let (head_before, before) = values(ws, &names, neutral).await?;
    let refs = names
        .into_iter()
        .map(|name| RefMove {
            before: before.get(&name).cloned().flatten(),
            name,
            after: None,
        })
        .collect();
    Ok(Pending {
        ws: ws.to_path_buf(),
        ws_id: ws_id.to_owned(),
        op: op.to_owned(),
        label,
        refs,
        head_before,
        snapshot: Vec::new(),
        neutral: neutral.clone(),
    })
}

impl Pending {
    /// Instantané (`snapshot::take`) des chemins que l'écriture va réécrire, pris avant elle.
    pub(crate) fn with_snapshot(self, snapshot: Vec<PathSnap>) -> Pending {
        Pending { snapshot, ..self }
    }

    /// Valeur d'avant de la référence `name` posée à `value` : une restauration par sha retire un stash
    /// qui n'est pas forcément en tête de `refs/stash`, et son annulation remet celui-là.
    pub(crate) fn with_before(mut self, name: &str, value: &str) -> Pending {
        for r in self.refs.iter_mut().filter(|r| r.name == name) {
            r.before = Some(value.to_owned());
        }
        self
    }

    /// Journalisée comme `op` (libellé `label`) plutôt que la sorte d'avant : un `stash pop` en conflit
    /// garde son stash, c'est une application.
    pub(crate) fn journaled_as(self, op: &str, label: String) -> Pending {
        Pending {
            op: op.to_owned(),
            label,
            ..self
        }
    }

    /// Juste après l'écriture, son verrou encore tenu : valeurs d'après et empreinte du disque de
    /// l'instantané (`seal`), relevées avant qu'un autre geste ne passe (sinon la ligne noterait l'état de
    /// celui-ci, et l'annuler déplacerait sa branche). Rien n'a bougé (ni HEAD, ni référence, aucun
    /// instantané : rien à remiser, fusion déjà faite) : `None`, aucune ligne, l'annulation suivante vise
    /// toujours la dernière vraie écriture. La ligne s'ajoute ensuite par `push`, sous la barrière.
    pub(crate) async fn close(self) -> Result<Option<UndoRow>, v1::Error> {
        let names: Vec<String> = self.refs.iter().map(|r| r.name.clone()).collect();
        let (head_after, after) = values(&self.ws, &names, &self.neutral).await?;
        let refs: Vec<RefMove> = self
            .refs
            .into_iter()
            .map(|r| RefMove {
                after: after.get(&r.name).cloned().flatten(),
                ..r
            })
            .collect();
        if self.snapshot.is_empty()
            && head_after == self.head_before
            && refs.iter().all(|r| r.before == r.after)
        {
            return Ok(None);
        }
        let (ws, mut snapshot) = (self.ws.clone(), self.snapshot);
        let snapshot = tokio::task::spawn_blocking(move || {
            snapshot::seal(&mut snapshot, &ws);
            snapshot
        })
        .await
        .map_err(|e| err("io", format!("seal: {e}")))?;
        Ok(Some(UndoRow {
            workspace_id: self.ws_id,
            op: self.op,
            label: self.label,
            refs,
            head_before: self.head_before,
            head_after,
            snapshot,
            created_at: now_ms(),
            ..Default::default()
        }))
    }

    /// `close` puis `push`, verrou et barrière tenus (annuler).
    pub(crate) async fn finish(self, ctx: &OpCtx) -> Result<(), v1::Error> {
        self.written(ctx).await.map(drop)
    }

    /// `finish` ; vrai si une ligne a été écrite (rien n'a bougé : aucune).
    pub(crate) async fn written(self, ctx: &OpCtx) -> Result<bool, v1::Error> {
        push(ctx, self.close().await?).await
    }
}

/// Ligne `row` (`Pending::close`) ajoutée au journal, sous la barrière d'écriture ; vrai si elle l'a été.
pub(crate) async fn push(ctx: &OpCtx, row: Option<UndoRow>) -> Result<bool, v1::Error> {
    #[cfg(test)]
    {
        let pause = ctx
            .projects
            .operations
            .before_journal
            .lock()
            .unwrap()
            .take();
        if let Some((reached, resume)) = pause {
            reached.notify_one();
            resume.notified().await;
        }
    }
    let Some(row) = row else {
        return Ok(false);
    };
    ctx.projects.db().undo_push(&row).map_err(db_err)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refs_never_options() {
        assert!(ref_ok("refs/heads/feature/x") && ref_ok("refs/stash"));
        for bad in [
            "refs/heads/-Cmain",
            "refs/heads/a/-f",
            "HEAD",
            "refs//x",
            "refs/heads/a b",
        ] {
            assert!(!ref_ok(bad), "{bad}");
        }
    }

    #[test]
    fn labels_in_french() {
        assert_eq!(label(OP_COMMIT, "Corrige x"), "Commit « Corrige x »");
        assert_eq!(label(OP_DISCARD, "3"), "Abandon de 3 fichiers");
        assert_eq!(label(OP_DISCARD, "1"), "Abandon de 1 fichier");
        assert_eq!(
            label(OP_CHERRY_PICK, &"a1b2c3d4e5".repeat(4)),
            "Cherry-pick de a1b2c3d"
        );
        assert_eq!(label(OP_RESET, "mixed"), "Réinitialisation (mixed)");
        assert_eq!(label(OP_TAG_DELETE, "v1"), "Tag v1 supprimé");
        assert_eq!(label(OP_UNDO, ""), "Annulation");
    }
}
