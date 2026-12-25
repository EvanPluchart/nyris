//! Mémoire résidente du démon (`Status.resident_bytes`).

/// Mémoire résidente actuelle du processus, en octets ; 0 si elle ne se lit pas. Sous macOS
/// `pti_resident_size` (`getrusage` rendrait le pic).
#[cfg(target_os = "macos")]
pub(crate) fn resident_bytes() -> u64 {
    let mut info = std::mem::MaybeUninit::<libc::proc_taskinfo>::zeroed();
    let size = std::mem::size_of::<libc::proc_taskinfo>() as libc::c_int;
    // SAFETY : `info` fait `size` octets ; `proc_pidinfo` n'écrit pas au-delà.
    let written = unsafe {
        libc::proc_pidinfo(
            libc::getpid(),
            libc::PROC_PIDTASKINFO,
            0,
            info.as_mut_ptr().cast(),
            size,
        )
    };
    if written != size {
        return 0;
    }
    // SAFETY : rempli en entier par `proc_pidinfo`.
    unsafe { info.assume_init() }.pti_resident_size
}

/// Sous Linux : pages résidentes (2ᵉ champ de `/proc/self/statm`) × taille de page.
#[cfg(target_os = "linux")]
pub(crate) fn resident_bytes() -> u64 {
    let pages = std::fs::read_to_string("/proc/self/statm")
        .ok()
        .and_then(|s| s.split_whitespace().nth(1)?.parse::<u64>().ok())
        .unwrap_or(0);
    // SAFETY : sans effet de bord.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    pages * u64::try_from(page).unwrap_or(0)
}

/// Sous Windows : `WorkingSetSize` du processus.
#[cfg(windows)]
pub(crate) fn resident_bytes() -> u64 {
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY : structure de `size` octets, pseudo-handle du processus courant (jamais fermé).
    unsafe {
        let mut counters: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        counters.cb = size;
        if GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) == 0 {
            return 0;
        }
        counters.WorkingSetSize as u64
    }
}

/// Ailleurs : inconnue.
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub(crate) fn resident_bytes() -> u64 {
    0
}

#[cfg(test)]
mod tests {
    /// Entre 1 Mio et 64 Gio : lue, et pas un pic ni une taille virtuelle.
    #[test]
    fn resident_bytes_is_plausible() {
        let bytes = super::resident_bytes();
        assert!((1 << 20..64 << 30).contains(&bytes), "{bytes}");
    }
}
