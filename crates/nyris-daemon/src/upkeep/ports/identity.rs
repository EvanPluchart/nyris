//! Identité d'un processus (PID et instant de départ : un PID réattribué a un autre départ) et arrêt
//! sûr d'un processus d'espace (`PortKill`). Copie de `nyris-pty-host/src/process_tree.rs` (même règle,
//! d'Orca `process_start_identity`), en `u32` comme le fil.
//!
//! Repris d'Orca (commit aa011193), Copyright (c) 2026 Lovecast Inc., licence MIT (voir
//! `THIRD_PARTY_NOTICES.md` et `LICENSES/Orca-MIT.txt`) : `native/orca-terminal-host/src/
//! process_inspect.rs` (`process_start_identity`).
//!
//! Sous Linux, `starttime` compte en tops d'horloge (10 ms) : deux processus du même PID lancés dans le
//! même top seraient confondus (quasi impossible, PID alloués en séquence). Sous Windows, le refus d'un
//! processus d'un autre utilisateur tient au noyau (`PROCESS_TERMINATE` refusé) : un démon lancé en
//! administrateur ne l'aurait pas.
//!
//! Jamais un PID ≤ 1 ni le démon. Le pty-host n'écoute jamais en TCP (socket Unix, tube nommé) : il
//! n'est jamais dans la table des ports attribués, seule porte de `PortKill` (`PortService::kill`).

use nyris_protocol::v1;

use crate::projects::err;

/// Identité d'un processus.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ProcId {
    pub(crate) pid: u32,
    pub(crate) start: u64,
}

/// Le PID tel que `kill(2)` le prend, s'il peut être visé : un `u32` au-delà d'`i32::MAX` deviendrait
/// négatif (`kill(-1)` toucherait tous les processus de l'utilisateur) ; ni ≤ 1 (`init`, `launchd`, le
/// groupe de l'appelant), ni le démon. Vérifié avant tout appel système.
pub(crate) fn target(pid: u32) -> Result<i32, v1::Error> {
    match i32::try_from(pid) {
        Ok(p) if p > 1 && pid != std::process::id() => Ok(p),
        _ => Err(err("invalid_argument", format!("PID {pid} refusé"))),
    }
}

fn gone(pid: u32) -> v1::Error {
    err("not_found", format!("process gone: {pid}"))
}

/// Instant de départ de `pid` (unité propre au système), s'il vit.
pub(crate) fn start_of(pid: u32) -> Option<u64> {
    info(pid).map(|i| i.start)
}

/// `id` vit toujours sous la même identité (le nettoyage, tâche 5, s'en sert avant de signaler).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn alive(id: ProcId) -> bool {
    start_of(id.pid) == Some(id.start)
}

/// SIGTERM (Unix) ou `TerminateProcess` (Windows) à `id`, après avoir relu son identité. Identité
/// changée ou processus parti : `not_found` « process gone ». Processus d'un autre utilisateur :
/// `invalid_argument`.
pub(crate) fn terminate(id: ProcId) -> Result<(), v1::Error> {
    let pid = target(id.pid)?;
    signal(pid, id)
}

/// Ce qu'on lit d'un processus.
#[cfg_attr(windows, allow(dead_code))]
struct Info {
    start: u64,
    uid: u32,
}

#[cfg(unix)]
fn signal(pid: i32, id: ProcId) -> Result<(), v1::Error> {
    let info = info(id.pid).filter(|i| i.start == id.start);
    let info = info.ok_or_else(|| gone(id.pid))?;
    // SAFETY: `getuid` n'a pas de précondition.
    if info.uid != unsafe { libc::getuid() } {
        return Err(err(
            "invalid_argument",
            format!("PID {} : autre utilisateur", id.pid),
        ));
    }
    // SAFETY: `kill(2)` n'a pas de précondition mémoire ; `pid` > 1 (`target`). ponytail: entre la
    // relecture et le signal, le PID pourrait sortir et être réattribué (quelques µs ; un pidfd la
    // fermerait sous Linux).
    if unsafe { libc::kill(pid, libc::SIGTERM) } == 0 {
        return Ok(());
    }
    match std::io::Error::last_os_error().raw_os_error() {
        Some(libc::ESRCH) => Err(gone(id.pid)),
        _ => Err(err(
            "invalid_argument",
            format!("PID {} : signal refusé", id.pid),
        )),
    }
}

#[cfg(target_os = "macos")]
fn info(pid: u32) -> Option<Info> {
    let pid = i32::try_from(pid).ok().filter(|&p| p > 0)?;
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
    (rc >= size).then(|| Info {
        start: info
            .pbi_start_tvsec
            .wrapping_mul(1_000_000)
            .wrapping_add(info.pbi_start_tvusec),
        uid: info.pbi_uid,
    })
}

#[cfg(target_os = "linux")]
fn info(pid: u32) -> Option<Info> {
    use std::os::unix::fs::MetadataExt;
    if pid == 0 {
        return None;
    }
    let dir = format!("/proc/{pid}");
    let uid = std::fs::metadata(&dir).ok()?.uid();
    let start = parse_stat(&std::fs::read_to_string(format!("{dir}/stat")).ok()?)?;
    Some(Info { start, uid })
}

/// `/proc/<pid>/stat` : après le nom entre parenthèses (qui peut en contenir), `starttime` est le 22e
/// champ.
#[cfg(any(target_os = "linux", test))]
fn parse_stat(stat: &str) -> Option<u64> {
    let fields: Vec<&str> = stat.rsplit_once(')')?.1.split_whitespace().collect();
    fields.get(19)?.parse().ok()
}

#[cfg(windows)]
mod win {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_ACCESS_RIGHTS,
        PROCESS_NAME_WIN32, QueryFullProcessImageNameW,
    };

    /// `STILL_ACTIVE` : code de sortie d'un processus qui vit.
    const STILL_ACTIVE: u32 = 259;

    /// Poignée de processus fermée à la destruction. Elle épingle l'objet noyau : tant qu'elle vit, le
    /// PID n'est pas réattribué.
    pub(super) struct Process(pub(super) HANDLE);

    impl Process {
        pub(super) fn open(pid: u32, access: PROCESS_ACCESS_RIGHTS) -> Option<Process> {
            // SAFETY: sans précondition ; une poignée nulle est un échec.
            let h = unsafe { OpenProcess(access, 0, pid) };
            (!h.is_null()).then_some(Process(h))
        }

        /// Instant de création (FILETIME en 100 ns), si le processus n'est pas sorti.
        pub(super) fn start(&self) -> Option<u64> {
            let mut code = 0u32;
            // SAFETY: poignée valide, `code` écrit par l'appel.
            if unsafe { GetExitCodeProcess(self.0, &mut code) } == 0 || code != STILL_ACTIVE {
                return None;
            }
            let zero = || FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            };
            let (mut created, mut exited, mut kernel, mut user) = (zero(), zero(), zero(), zero());
            // SAFETY: poignée valide, quatre FILETIME écrits par l'appel.
            let ok = unsafe {
                GetProcessTimes(self.0, &mut created, &mut exited, &mut kernel, &mut user)
            };
            (ok != 0).then(|| {
                (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime)
            })
        }

        pub(super) fn image(&self) -> Option<std::path::PathBuf> {
            use std::os::windows::ffi::OsStringExt;
            let mut buf = vec![0u16; 32 * 1024];
            let mut len = buf.len() as u32;
            // SAFETY: `buf` tient `len` unités ; l'appel y écrit `len` unités sans le zéro final.
            let ok = unsafe {
                QueryFullProcessImageNameW(self.0, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len)
            };
            (ok != 0).then(|| std::ffi::OsString::from_wide(&buf[..len as usize]).into())
        }
    }

    impl Drop for Process {
        fn drop(&mut self) {
            // SAFETY: poignée ouverte par `open`, fermée une fois.
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(windows)]
fn info(pid: u32) -> Option<Info> {
    use windows_sys::Win32::System::Threading::PROCESS_QUERY_LIMITED_INFORMATION;
    let start = win::Process::open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?.start()?;
    Some(Info { start, uid: 0 })
}

/// Chemin de l'exécutable de `pid` (`QueryFullProcessImageNameW`) et son départ, lus sur une même
/// poignée : un PID réattribué entre les deux est impossible.
#[cfg(windows)]
pub(crate) fn image_and_start(pid: u32) -> (Option<std::path::PathBuf>, Option<u64>) {
    use windows_sys::Win32::System::Threading::PROCESS_QUERY_LIMITED_INFORMATION;
    match win::Process::open(pid, PROCESS_QUERY_LIMITED_INFORMATION) {
        Some(p) => (p.image(), p.start()),
        None => (None, None),
    }
}

/// Une seule poignée pour la relecture et l'arrêt : elle épingle le processus, aucun PID réattribué
/// entre les deux. Un processus d'un autre utilisateur refuse `PROCESS_TERMINATE` (démon non élevé).
#[cfg(windows)]
fn signal(_pid: i32, id: ProcId) -> Result<(), v1::Error> {
    use windows_sys::Win32::System::Threading::{
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, TerminateProcess,
    };
    let access = PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION;
    let Some(process) = win::Process::open(id.pid, access) else {
        return match start_of(id.pid) {
            Some(_) => Err(err(
                "invalid_argument",
                format!("PID {} : accès refusé", id.pid),
            )),
            None => Err(gone(id.pid)),
        };
    };
    if process.start() != Some(id.start) {
        return Err(gone(id.pid));
    }
    // SAFETY: poignée valide ouverte avec PROCESS_TERMINATE.
    if unsafe { TerminateProcess(process.0, 1) } == 0 {
        return Err(err(
            "invalid_argument",
            format!("PID {} : arrêt refusé", id.pid),
        ));
    }
    Ok(())
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn info(_pid: u32) -> Option<Info> {
    None
}

#[cfg(not(any(unix, windows)))]
fn signal(_pid: i32, id: ProcId) -> Result<(), v1::Error> {
    Err(gone(id.pid))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le test lui-même, lu deux fois : même instant de départ, et vivant sous cette identité.
    #[test]
    fn start_is_stable() {
        let pid = std::process::id();
        let start = start_of(pid).expect("instant de départ du test");
        assert_eq!(start_of(pid), Some(start));
        assert!(alive(ProcId { pid, start }));
        assert!(!alive(ProcId {
            pid,
            start: start + 1
        }));
    }

    #[test]
    fn parses_linux_stat() {
        let stat = "42 (a) b (c)) S 7 9 9 34816 9 4194304 0 0 0 0 0 0 0 0 20 0 1 0 123456 0 0";
        assert_eq!(parse_stat(stat), Some(123456));
    }

    /// Jamais un PID ≤ 1, le démon, ni un `u32` qui deviendrait négatif (`kill(-1)`) : refusés avant
    /// tout appel système, même avec une identité.
    #[test]
    fn never_targets_pid_one_or_less() {
        for pid in [0, 1, std::process::id(), u32::MAX, i32::MAX as u32 + 1] {
            let e = terminate(ProcId { pid, start: 7 }).unwrap_err();
            assert_eq!(e.code, "invalid_argument", "{pid}");
        }
        assert_eq!(target(42).unwrap(), 42);
    }
}
