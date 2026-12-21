//! Fermeture de tout l'arbre d'un shell (capacité `pty.kill_tree.v1`, Unix) : instantané des
//! descendants, signal aux groupes du shell et du premier plan, puis SIGKILL après 2 s à ceux de ces
//! groupes encore vivants sous la même identité (PID et instant de départ : un PID réattribué n'est
//! jamais tué). Une tâche d'arrière-plan d'un autre groupe garde ce que SIGHUP a décidé (`nohup`).
//!
//! Repris d'Orca (commit aa011193), Copyright (c) 2026 Lovecast Inc., licence MIT (voir
//! `THIRD_PARTY_NOTICES.md` et `LICENSES/Orca-MIT.txt`) : identité de démarrage de
//! `native/orca-terminal-host/src/process_inspect.rs` (`process_start_identity`), délai
//! `DESCENDANT_KILL_GRACE_MS` de `src/main/pty/process-retirement/pty-descendant-termination.ts`,
//! tâches du shell épargnées comme `pty-shell-job-preservation.ts`.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

/// Grâce entre le signal et SIGKILL (Orca `DESCENDANT_KILL_GRACE_MS`). Le retrait de l'hôte après
/// inactivité (60 s) vient toujours après : le thread de grâce n'est pas coupé.
const GRACE: Duration = Duration::from_secs(2);

/// Identité d'un processus : un PID réattribué a un autre instant de départ.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ProcId {
    pub pid: i32,
    pub start: u64,
}

/// Ligne de la table des processus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Row {
    id: ProcId,
    ppid: i32,
    pgid: i32,
}

/// Descendants de `root` (lui exclu) et leur groupe, d'après un instantané de la table.
pub fn descendants(root: i32) -> Vec<(ProcId, i32)> {
    let mut children: HashMap<i32, Vec<Row>> = HashMap::new();
    for row in table() {
        children.entry(row.ppid).or_default().push(row);
    }
    let mut found = Vec::new();
    let mut seen = HashSet::from([root]);
    let mut todo = vec![root];
    while let Some(parent) = todo.pop() {
        for row in children.get(&parent).into_iter().flatten() {
            if seen.insert(row.id.pid) {
                found.push((row.id, row.pgid));
                todo.push(row.id.pid);
            }
        }
    }
    found
}

/// `id` vit toujours sous la même identité.
pub fn alive(id: ProcId) -> bool {
    row(id.pid).is_some_and(|row| row.id == id)
}

/// Groupes à signaler : celui du shell, puis celui du premier plan s'il diffère. Jamais un groupe
/// ≤ 1 (`kill(-1)` toucherait tous les processus de l'utilisateur, `kill(0)` le groupe de l'hôte) :
/// rien du tout si le shell n'en a pas un valide.
fn signal_groups(shell: i32, foreground: Option<i32>) -> Vec<i32> {
    if shell <= 1 {
        return Vec::new();
    }
    let mut groups = vec![shell];
    groups.extend(foreground.filter(|&g| g > 1 && g != shell));
    groups
}

/// Processus à tuer après la grâce : ceux de `targets` encore vivants sous la même identité, jamais
/// un PID ≤ 1.
fn survivors(targets: &[ProcId], alive: impl Fn(ProcId) -> bool) -> Vec<i32> {
    targets
        .iter()
        .filter(|&&id| id.pid > 1 && alive(id))
        .map(|id| id.pid)
        .collect()
}

/// Ferme l'arbre du shell `shell` (chef de session, son groupe porte son PID) : `signal` aux groupes
/// du shell et du premier plan `foreground`, puis SIGKILL après [`GRACE`], sur un thread détaché qui
/// ne tient que l'instantané (la session peut être oubliée entre-temps). Rend l'erreur du signal au
/// groupe du shell.
pub fn kill(shell: i32, foreground: Option<i32>, signal: i32) -> std::io::Result<()> {
    let groups = signal_groups(shell, foreground);
    if groups.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("PID de shell invalide : {shell}"),
        ));
    }
    // Instantané avant tout signal : une fois le shell sorti, ses enfants changent de parent.
    let mut targets: Vec<ProcId> = descendants(shell)
        .into_iter()
        .filter(|(_, pgid)| groups.contains(pgid))
        .map(|(id, _)| id)
        .collect();
    // Le shell lui-même, s'il ignore le signal.
    targets.extend(row(shell).map(|row| row.id));
    let mut result = Ok(());
    for group in groups {
        // SAFETY: `kill(2)` n'a pas de précondition mémoire.
        if unsafe { libc::kill(-group, signal) } != 0 && group == shell {
            result = Err(std::io::Error::last_os_error());
        }
    }
    let spawned = std::thread::Builder::new()
        .name("pty-kill-tree".into())
        .spawn(move || {
            std::thread::sleep(GRACE);
            for pid in survivors(&targets, alive) {
                // SAFETY: comme plus haut. ponytail: entre `alive` et `kill`, le PID pourrait sortir
                // et être réattribué (quelques µs ; un pidfd la fermerait sous Linux).
                unsafe { libc::kill(pid, libc::SIGKILL) };
            }
        });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "pas de thread de grâce : descendants non tués");
    }
    result
}

#[cfg(target_os = "macos")]
fn table() -> Vec<Row> {
    // SAFETY: tampon nul, taille 0 : rend le nombre de PID, sans rien écrire.
    let count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
    if count <= 0 {
        return Vec::new();
    }
    // Marge pour les processus nés entre les deux appels.
    let mut pids = vec![0 as libc::pid_t; count as usize + 64];
    let size = std::mem::size_of_val(pids.as_slice()) as libc::c_int;
    // SAFETY: `proc_listallpids` écrit au plus `size` octets de `pid_t` dans `pids` et rend leur nombre.
    let count = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), size) };
    pids.truncate(count.max(0) as usize);
    pids.into_iter().filter_map(row).collect()
}

#[cfg(target_os = "macos")]
fn row(pid: i32) -> Option<Row> {
    if pid <= 0 {
        return None;
    }
    // SAFETY: `proc_bsdinfo` est une structure C simple, valide à zéro.
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
    // SAFETY: `proc_pidinfo` écrit au plus `size` octets dans `info` pour PROC_PIDTBSDINFO.
    let rc = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            (&raw mut info).cast::<libc::c_void>(),
            size,
        )
    };
    if rc < size {
        return None;
    }
    Some(Row {
        id: ProcId {
            pid,
            start: info
                .pbi_start_tvsec
                .wrapping_mul(1_000_000)
                .wrapping_add(info.pbi_start_tvusec),
        },
        ppid: info.pbi_ppid as i32,
        pgid: info.pbi_pgid as i32,
    })
}

#[cfg(target_os = "linux")]
fn table() -> Vec<Row> {
    let Ok(dir) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    dir.filter_map(|e| e.ok()?.file_name().to_str()?.parse().ok())
        .filter_map(row)
        .collect()
}

#[cfg(target_os = "linux")]
fn row(pid: i32) -> Option<Row> {
    if pid <= 0 {
        return None;
    }
    parse_stat(
        pid,
        &std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?,
    )
}

/// `/proc/<pid>/stat` : après le nom entre parenthèses (qui peut en contenir), état, ppid, pgrp, …,
/// `starttime` (22e champ).
#[cfg(any(target_os = "linux", test))]
fn parse_stat(pid: i32, stat: &str) -> Option<Row> {
    let fields: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
    Some(Row {
        id: ProcId {
            pid,
            start: fields.get(19)?.parse().ok()?,
        },
        ppid: fields.get(1)?.parse().ok()?,
        pgid: fields.get(2)?.parse().ok()?,
    })
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn table() -> Vec<Row> {
    Vec::new()
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn row(_pid: i32) -> Option<Row> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Même PID, autre instant de départ : jamais tué ; même identité : tué.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn kill_tree_checks_identity() {
        let me = row(std::process::id() as i32).unwrap().id;
        let reused = ProcId {
            start: me.start + 1,
            ..me
        };
        assert!(alive(me));
        assert!(!alive(reused));
        assert_eq!(survivors(&[reused], alive), Vec::<i32>::new());
        assert_eq!(survivors(&[me, reused], alive), [me.pid]);
    }

    /// Un enfant lancé par le test est dans l'instantané, avec son identité et son groupe.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn descendants_lists_child() {
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let pid = child.id() as i32;
        let found = descendants(std::process::id() as i32);
        let _ = child.kill();
        let _ = child.wait();
        let me = row(std::process::id() as i32).unwrap();
        let (id, pgid) = found.into_iter().find(|(id, _)| id.pid == pid).unwrap();
        assert_eq!(pgid, me.pgid);
        assert!(id.start >= me.id.start);
    }

    /// Jamais un groupe ou un PID ≤ 1 : `kill(-1)` toucherait tous les processus de l'utilisateur,
    /// `kill(0)` le groupe de l'hôte, le PID 1 est `init`/`launchd`.
    #[test]
    fn never_signals_pid_one_or_less() {
        assert_eq!(signal_groups(42, None), [42]);
        assert_eq!(signal_groups(42, Some(43)), [42, 43]);
        assert_eq!(signal_groups(42, Some(42)), [42]);
        for foreground in [0, 1, -1, -42] {
            assert_eq!(signal_groups(42, Some(foreground)), [42], "{foreground}");
        }
        for shell in [1, 0, -1] {
            assert_eq!(signal_groups(shell, Some(43)), Vec::<i32>::new(), "{shell}");
        }
        let id = |pid| ProcId { pid, start: 7 };
        assert_eq!(survivors(&[id(1), id(0), id(-1), id(42)], |_| true), [42]);
    }

    #[test]
    fn parses_linux_stat() {
        let stat = "42 (a) b (c)) S 7 9 9 34816 9 4194304 0 0 0 0 0 0 0 0 20 0 1 0 123456 0 0";
        let row = parse_stat(42, stat).unwrap();
        assert_eq!(
            row,
            Row {
                id: ProcId {
                    pid: 42,
                    start: 123456
                },
                ppid: 7,
                pgid: 9
            }
        );
    }
}
