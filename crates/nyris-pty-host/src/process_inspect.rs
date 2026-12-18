//! Inspection des processus d'un PTY (capacité `pty.inspect.v1`) : groupe au premier plan et dossier
//! courant d'un processus. Sert de repli au suivi du dossier courant quand l'intégration au shell est
//! absente (spec §5.3).
//!
//! Repris d'Orca, `native/orca-terminal-host/src/process_inspect.rs` (commit aa011193), Copyright (c)
//! 2026 Lovecast Inc., licence MIT (voir `THIRD_PARTY_NOTICES.md` et `LICENSES/Orca-MIT.txt`). Gardé :
//! `foreground_pgrp`. Retiré : noms de processus, enfants, identité de démarrage, job objects Windows.
//! Ajouté : `process_cwd` (`proc_pidinfo(PROC_PIDVNODEPATHINFO)` sous macOS, `/proc/<pid>/cwd` sous
//! Linux, comme `process-cwd.ts` d'Orca).

use std::os::fd::RawFd;

/// Groupe de processus au premier plan du terminal dont `fd` est le maître.
pub fn foreground_pgrp(fd: RawFd) -> Option<i32> {
    // SAFETY: `fd` est un maître de PTY ouvert, tenu par la session pendant l'appel.
    let pgrp = unsafe { libc::tcgetpgrp(fd) };
    (pgrp > 0).then_some(pgrp)
}

#[cfg(target_os = "macos")]
pub fn process_cwd(pid: i32) -> Option<String> {
    if pid <= 0 {
        return None;
    }
    // SAFETY: `proc_vnodepathinfo` est une structure C simple, valide à zéro.
    let mut info: libc::proc_vnodepathinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_vnodepathinfo>() as libc::c_int;
    // SAFETY: `proc_pidinfo` écrit au plus `size` octets dans `info` pour PROC_PIDVNODEPATHINFO.
    let rc = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDVNODEPATHINFO,
            0,
            (&raw mut info).cast::<libc::c_void>(),
            size,
        )
    };
    if rc < size {
        return None;
    }
    // `vip_path` : MAXPATHLEN octets terminés par NUL, découpés en `[[c_char; 32]; 32]` par `libc`.
    let path: Vec<u8> = info
        .pvi_cdir
        .vip_path
        .iter()
        .flatten()
        .map(|&c| c as u8)
        .take_while(|&b| b != 0)
        .collect();
    let path = String::from_utf8(path).ok()?;
    (!path.is_empty()).then_some(path)
}

#[cfg(target_os = "linux")]
pub fn process_cwd(pid: i32) -> Option<String> {
    if pid <= 0 {
        return None;
    }
    let path = std::fs::read_link(format!("/proc/{pid}/cwd")).ok()?;
    path.into_os_string().into_string().ok()
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub fn process_cwd(_pid: i32) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn reads_own_cwd() {
        let pid = std::process::id() as i32;
        let cwd = std::env::current_dir().unwrap().canonicalize().unwrap();
        let found = std::path::PathBuf::from(process_cwd(pid).unwrap());
        assert_eq!(found.canonicalize().unwrap(), cwd);
        assert_eq!(process_cwd(0), None);
    }
}
