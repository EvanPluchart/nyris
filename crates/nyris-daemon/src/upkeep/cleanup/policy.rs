//! Politique de nettoyage (`daemon_settings`, clé `cleanup`) : les règles d'Orca, à un écart près
//! (`keep_when = any-local-files` par défaut, spec décision 20). Lue en réparant chaque champ ; écrite par
//! `CleanupPolicySet`, qui refuse toute valeur hors bornes (`invalid_argument`).
//!
//! Repris d'Orca (commit aa011193), Copyright (c) 2026 Lovecast Inc., licence MIT (voir
//! `THIRD_PARTY_NOTICES.md` et `LICENSES/Orca-MIT.txt`) : `src/shared/workspace-cleanup/
//! workspace-cleanup-policy.ts` (règles, valeurs par défaut, réparation champ par champ, bornes des jours).

use nyris_protocol::v1;
use serde_json::{Value, json};

use crate::db::Db;
use crate::projects::err;

pub(crate) const MIN_DAYS: u32 = 1;
pub(crate) const MAX_DAYS: u32 = 3650;
/// Clé de `daemon_settings`.
pub(crate) const KEY: &str = "cleanup";

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TimeRule {
    pub enabled: bool,
    pub after_days: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum InactiveAction {
    Delete,
    Sleep,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum KeepWhen {
    Uncommitted,
    AnyLocalFiles,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rules {
    pub bot_workspaces: bool,
    pub merged: bool,
    pub unchanged: TimeRule,
    pub inactive: TimeRule,
    pub inactive_action: InactiveAction,
    pub automation_runs: bool,
    pub orchestration_workers: bool,
    pub keep_when: KeepWhen,
}

impl Default for Rules {
    /// Orca, sauf `keep_when`.
    fn default() -> Self {
        Rules {
            bot_workspaces: true,
            merged: false,
            unchanged: TimeRule {
                enabled: false,
                after_days: 1,
            },
            inactive: TimeRule {
                enabled: false,
                after_days: 30,
            },
            inactive_action: InactiveAction::Delete,
            automation_runs: false,
            orchestration_workers: false,
            keep_when: KeepWhen::AnyLocalFiles,
        }
    }
}

impl InactiveAction {
    fn id(self) -> &'static str {
        match self {
            InactiveAction::Delete => "delete",
            InactiveAction::Sleep => "sleep",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s {
            "delete" => Some(InactiveAction::Delete),
            "sleep" => Some(InactiveAction::Sleep),
            _ => None,
        }
    }
}

impl KeepWhen {
    fn id(self) -> &'static str {
        match self {
            KeepWhen::Uncommitted => "uncommitted",
            KeepWhen::AnyLocalFiles => "any-local-files",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        match s {
            "uncommitted" => Some(KeepWhen::Uncommitted),
            "any-local-files" => Some(KeepWhen::AnyLocalFiles),
            _ => None,
        }
    }
}

/// Jours arrondis puis bornés ; pas un nombre : `None`.
fn days(v: Option<&Value>) -> Option<u32> {
    let n = v?.as_f64()?.round();
    // `as` sature ; NaN n'existe pas en JSON.
    Some((n.clamp(f64::from(MIN_DAYS), f64::from(MAX_DAYS))) as u32)
}

/// Chaque champ réparé seul : absent ou invalide, il prend sa valeur par défaut.
pub(crate) fn normalize(v: &Value) -> Rules {
    let d = Rules::default();
    let flag = |k: &str, def: bool| v.get(k).and_then(Value::as_bool).unwrap_or(def);
    let time = |k: &str, def: TimeRule| {
        let r = v.get(k);
        TimeRule {
            enabled: r
                .and_then(|r| r.get("enabled"))
                .and_then(Value::as_bool)
                .unwrap_or(def.enabled),
            after_days: days(r.and_then(|r| r.get("after_days"))).unwrap_or(def.after_days),
        }
    };
    let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default();
    Rules {
        bot_workspaces: flag("bot_workspaces", d.bot_workspaces),
        merged: flag("merged", d.merged),
        unchanged: time("unchanged", d.unchanged),
        inactive: time("inactive", d.inactive),
        inactive_action: InactiveAction::parse(text("inactive_action"))
            .unwrap_or(d.inactive_action),
        automation_runs: flag("automation_runs", d.automation_runs),
        orchestration_workers: flag("orchestration_workers", d.orchestration_workers),
        keep_when: KeepWhen::parse(text("keep_when")).unwrap_or(d.keep_when),
    }
}

impl Rules {
    /// Une règle active, celle des bots comprise.
    pub(crate) fn has_enabled(&self) -> bool {
        self.bot_workspaces || self.has_enabled_general()
    }

    /// Une règle active hors celle des bots.
    pub(crate) fn has_enabled_general(&self) -> bool {
        self.merged
            || self.unchanged.enabled
            || self.inactive.enabled
            || self.automation_runs
            || self.orchestration_workers
    }

    fn to_json(self) -> Value {
        let time = |t: TimeRule| json!({ "enabled": t.enabled, "after_days": t.after_days });
        json!({
            "bot_workspaces": self.bot_workspaces,
            "merged": self.merged,
            "unchanged": time(self.unchanged),
            "inactive": time(self.inactive),
            "inactive_action": self.inactive_action.id(),
            "automation_runs": self.automation_runs,
            "orchestration_workers": self.orchestration_workers,
            "keep_when": self.keep_when.id(),
        })
    }

    pub(crate) fn to_proto(self) -> v1::CleanupPolicy {
        let time = |t: TimeRule| {
            Some(v1::CleanupTimeRule {
                enabled: t.enabled,
                after_days: t.after_days,
            })
        };
        v1::CleanupPolicy {
            bot_workspaces: self.bot_workspaces,
            merged: self.merged,
            unchanged: time(self.unchanged),
            inactive: time(self.inactive),
            inactive_action: self.inactive_action.id().into(),
            keep_when: self.keep_when.id().into(),
            automation_runs: self.automation_runs,
            orchestration_workers: self.orchestration_workers,
        }
    }

    /// Politique d'un client, vérifiée : règle de temps absente, jours hors de `MIN_DAYS..=MAX_DAYS`, action
    /// ou garde inconnue : `invalid_argument`. Rien n'est réparé en silence.
    pub(crate) fn from_proto(p: &v1::CleanupPolicy) -> Result<Rules, v1::Error> {
        let bad = |what: &str| {
            err(
                "invalid_argument",
                format!("invalid cleanup policy: {what}"),
            )
        };
        let time = |t: Option<&v1::CleanupTimeRule>, name: &str| {
            let t = t.ok_or_else(|| bad(&format!("{name} missing")))?;
            if !(MIN_DAYS..=MAX_DAYS).contains(&t.after_days) {
                return Err(bad(&format!(
                    "{name}.after_days out of {MIN_DAYS}..={MAX_DAYS}"
                )));
            }
            Ok(TimeRule {
                enabled: t.enabled,
                after_days: t.after_days,
            })
        };
        Ok(Rules {
            bot_workspaces: p.bot_workspaces,
            merged: p.merged,
            unchanged: time(p.unchanged.as_ref(), "unchanged")?,
            inactive: time(p.inactive.as_ref(), "inactive")?,
            inactive_action: InactiveAction::parse(&p.inactive_action)
                .ok_or_else(|| bad("inactive_action"))?,
            automation_runs: p.automation_runs,
            orchestration_workers: p.orchestration_workers,
            keep_when: KeepWhen::parse(&p.keep_when).ok_or_else(|| bad("keep_when"))?,
        })
    }

    /// Politique rangée, réparée ; absente ou illisible : les valeurs par défaut.
    pub(crate) fn load(db: &Db) -> Rules {
        match db.setting_get(KEY) {
            Ok(Some(v)) => normalize(&v),
            Ok(None) => Rules::default(),
            Err(e) => {
                tracing::warn!(error = %e, "politique de nettoyage illisible : valeurs par défaut");
                Rules::default()
            }
        }
    }

    pub(crate) fn store(self, db: &Db) -> rusqlite::Result<()> {
        db.setting_put(KEY, &self.to_json())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_orca_except_keep_when() {
        let d = Rules::default();
        assert!(d.bot_workspaces && !d.merged && !d.automation_runs && !d.orchestration_workers);
        assert_eq!(
            (d.unchanged, d.inactive),
            (
                TimeRule {
                    enabled: false,
                    after_days: 1
                },
                TimeRule {
                    enabled: false,
                    after_days: 30
                }
            )
        );
        assert_eq!(d.inactive_action, InactiveAction::Delete);
        assert_eq!(d.keep_when, KeepWhen::AnyLocalFiles);
        assert!(d.has_enabled() && !d.has_enabled_general());
        assert_eq!(normalize(&json!({})), d);
        assert_eq!(normalize(&json!("x")), d);
    }

    #[test]
    fn normalize_repairs_each_field() {
        let r = normalize(&json!({
            "merged": true,
            "unchanged": { "enabled": true, "after_days": 0 },
            "inactive": { "enabled": "oui", "after_days": 9999 },
            "inactive_action": "x",
            "keep_when": "uncommitted",
        }));
        assert!(r.bot_workspaces, "absent : défaut");
        assert!(r.merged);
        assert_eq!(
            r.unchanged,
            TimeRule {
                enabled: true,
                after_days: 1
            }
        );
        assert_eq!(
            r.inactive,
            TimeRule {
                enabled: false,
                after_days: 3650
            }
        );
        assert_eq!(r.inactive_action, InactiveAction::Delete);
        assert_eq!(r.keep_when, KeepWhen::Uncommitted);
        let r = normalize(
            &json!({ "unchanged": { "after_days": 2.6 }, "inactive": { "after_days": -4 },
            "inactive_action": "sleep", "bot_workspaces": false }),
        );
        assert_eq!((r.unchanged.after_days, r.inactive.after_days), (3, 1));
        assert_eq!(r.inactive_action, InactiveAction::Sleep);
        assert!(!r.bot_workspaces);
        // Aller-retour par le JSON rangé.
        assert_eq!(normalize(&r.to_json()), r);
    }

    /// `CleanupPolicySet` : rien n'est réparé, toute valeur hors bornes est refusée.
    #[test]
    fn from_proto_rejects_out_of_range() {
        let ok = Rules::default().to_proto();
        assert_eq!(Rules::from_proto(&ok).unwrap(), Rules::default());
        let cases: [fn(&mut v1::CleanupPolicy); 6] = [
            |p| p.unchanged = None,
            |p| p.inactive.as_mut().unwrap().after_days = 0,
            |p| p.unchanged.as_mut().unwrap().after_days = MAX_DAYS + 1,
            |p| p.inactive_action = "archive".into(),
            |p| p.keep_when = String::new(),
            |p| p.keep_when = "any-local-files ".into(),
        ];
        for (i, f) in cases.iter().enumerate() {
            let mut p = ok.clone();
            f(&mut p);
            assert_eq!(
                Rules::from_proto(&p).unwrap_err().code,
                "invalid_argument",
                "cas {i}"
            );
        }
    }
}
