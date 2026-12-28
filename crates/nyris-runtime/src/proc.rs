//! Processus (J6a) : parent d'un processus, pour que `nyris hook` joigne le pid de l'agent qui l'a lancé.

/// Pid du parent de `pid` ; `None` s'il est inconnu (processus disparu, Windows).
#[cfg(target_os = "linux")]
pub fn parent_pid(pid: u32) -> Option<u32> {
    let stat = std::fs::read(format!("/proc/{pid}/stat")).ok()?;
    let stat = String::from_utf8_lossy(&stat);
    // `pid (comm) state ppid …` : `comm` peut contenir des espaces et des parenthèses, on part de la
    // dernière `)`.
    let rest = &stat[stat.rfind(')')? + 1..];
    let ppid: u32 = rest.split_whitespace().nth(1)?.parse().ok()?;
    (ppid > 0).then_some(ppid)
}

/// Pid du parent de `pid` (`proc_pidinfo(PROC_PIDTBSDINFO)`) ; `None` s'il est inconnu.
#[cfg(target_os = "macos")]
pub fn parent_pid(pid: u32) -> Option<u32> {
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
    (rc >= size && info.pbi_ppid > 0).then_some(info.pbi_ppid)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub fn parent_pid(_pid: u32) -> Option<u32> {
    None
}

/// Pid du parent du processus courant ; `None` sous Windows.
#[cfg(unix)]
pub fn own_parent() -> Option<u32> {
    // SAFETY: `getppid` n'échoue jamais.
    let ppid = unsafe { libc::getppid() };
    u32::try_from(ppid).ok().filter(|&p| p > 0)
}

#[cfg(not(unix))]
pub fn own_parent() -> Option<u32> {
    None
}

#[cfg(test)]
mod tests {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn parent_of_self_is_getppid() {
        let me = std::process::id();
        assert_eq!(super::parent_pid(me), super::own_parent());
        assert!(super::own_parent().is_some());
        assert_eq!(super::parent_pid(0), None);
    }
}
