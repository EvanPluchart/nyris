//! Badge du Dock (J6c, spec §5.8 ; Orca `dockUnreadBadge: false`) : le nombre de terminaux qui ont
//! besoin de vous, hors espaces en sourdine, par `NSApp.dockTile.setBadgeLabel`. Réglage
//! `notifications.dock_badge`, désactivé par défaut. macOS seulement ; le lanceur Linux est en J14.
//!
//! Défaut repris d'Orca (MIT, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`) :
//! `src/shared/notifications/notification-settings-defaults.ts`. Voir `THIRD_PARTY_NOTICES.md`.

use std::collections::HashSet;

use crate::agent_badge::AgentStates;
use crate::attention::model;

/// Terminaux qui ont besoin de vous, hors espaces en sourdine (`muted`).
pub(crate) fn badge_count(states: &AgentStates, muted: &HashSet<String>) -> usize {
    states
        .states()
        .iter()
        .filter(|(id, s)| {
            model::needs_you(s) && !states.space_of(id).is_some_and(|ws| muted.contains(ws))
        })
        .count()
}

/// Libellé du badge ; 0 : aucun.
pub(crate) fn badge_label(n: usize) -> Option<String> {
    (n > 0).then(|| n.to_string())
}

/// Pose le badge du Dock (`None` : l'efface). Ailleurs que sous macOS : rien.
pub(crate) fn set_badge(label: Option<&str>) {
    #[cfg(test)]
    SET.with(|calls| calls.borrow_mut().push(label.map(str::to_owned)));
    #[cfg(all(target_os = "macos", not(test)))]
    macos::set_badge(label);
    #[cfg(any(not(target_os = "macos"), test))]
    let _ = label;
}

#[cfg(test)]
thread_local! {
    /// Appels de `set_badge` (tests) : la plateforme de test n'a pas de Dock.
    pub(crate) static SET: std::cell::RefCell<Vec<Option<String>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Messages Objective-C bruts, comme `dead_key.rs` : aucun crate ni feature de plus.
#[cfg(all(target_os = "macos", not(test)))]
mod macos {
    use std::ffi::CString;

    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2::{MainThreadMarker, msg_send};

    pub(super) fn set_badge(label: Option<&str>) {
        // AppKit sur le fil principal seulement.
        if MainThreadMarker::new().is_none() {
            return;
        }
        let (Some(app_class), Some(string_class)) =
            (AnyClass::get(c"NSApplication"), AnyClass::get(c"NSString"))
        else {
            return;
        };
        unsafe {
            let app: Option<Retained<AnyObject>> = msg_send![app_class, sharedApplication];
            let Some(app) = app else {
                return;
            };
            let tile: Option<Retained<AnyObject>> = msg_send![&app, dockTile];
            let Some(tile) = tile else {
                return;
            };
            let text = label.and_then(|l| CString::new(l).ok());
            let string: Option<Retained<AnyObject>> = match &text {
                Some(c) => msg_send![string_class, stringWithUTF8String: c.as_ptr()],
                None => None,
            };
            let _: () = msg_send![&tile, setBadgeLabel: string.as_deref()];
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use nyris_protocol::v1;

    use super::*;
    use crate::attention::model::tests::st;

    fn model(cx: &mut TestAppContext) -> gpui::Entity<AgentStates> {
        let m = cx.update(AgentStates::install);
        m.update(cx, |m, cx| {
            for (id, ws, status, seen) in [
                ("b", "w1", v1::AgentStatus::Blocked, false),
                ("d", "w1", v1::AgentStatus::Done, false),
                ("w", "w1", v1::AgentStatus::Working, false),
                ("v", "w1", v1::AgentStatus::Done, true),
                ("m", "w2", v1::AgentStatus::Blocked, false),
            ] {
                m.set_space(id, ws);
                m.set(id, st(status, seen), cx);
            }
        });
        m
    }

    #[gpui::test]
    fn badge_counts_needs_you(cx: &mut TestAppContext) {
        let m = model(cx);
        let n = m.read_with(cx, |m, _| badge_count(m, &HashSet::from(["w2".to_owned()])));
        assert_eq!(n, 2);
    }

    #[gpui::test]
    fn badge_ignores_muted_spaces(cx: &mut TestAppContext) {
        let m = model(cx);
        let all = m.read_with(cx, |m, _| badge_count(m, &HashSet::new()));
        let muted = m.read_with(cx, |m, _| {
            badge_count(m, &HashSet::from(["w1".to_owned(), "w2".to_owned()]))
        });
        assert_eq!((all, muted), (3, 0));
    }

    #[test]
    fn badge_label_forms() {
        assert_eq!(badge_label(0), None);
        assert_eq!(badge_label(3).as_deref(), Some("3"));
    }
}
