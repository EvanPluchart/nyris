//! Création d'un PTY Unix et lancement de son enfant sans allocation après
//! `fork()` (seuls des appels async-signal-safe avant `execve`), maîtres
//! `O_NONBLOCK`, `IUTF8`.
//!
//! Repris d'Orca, `native/orca-terminal-host/src/unix_pty.rs` (commit aa011193),
//! Copyright (c) 2026 Lovecast Inc., licence MIT (voir `THIRD_PARTY_NOTICES.md`
//! et `LICENSES/Orca-MIT.txt`). Retiré : `pts_name`, tube de réveil, nom de
//! terminal explicite. Ajouté : `UnixPtyChild::try_wait`,
//! `UnixPtyMaster::raw_fd` (inspection, voir `process_inspect`).

use std::ffi::CString;
use std::fs::File;
use std::io;
use std::os::unix::io::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::sync::Mutex;

/// Sérialise la courte fenêtre `openpty`/`pipe`/`set_cloexec`/`fork` du parent :
/// deux lancements simultanés ne peuvent pas faire fuir un descripteur sans
/// `FD_CLOEXEC` dans l'enfant de l'autre. L'enfant ne touche jamais ce verrou.
static FORK_FD_LOCK: Mutex<()> = Mutex::new(());

const STEP_SETSID: i32 = 1;
const STEP_TIOCSCTTY: i32 = 2;
const STEP_DUP2: i32 = 3;
const STEP_CHDIR: i32 = 4;
const STEP_EXEC: i32 = 5;

#[cfg(target_os = "linux")]
const CLOSE_RANGE_CLOEXEC: libc::c_uint = 1 << 2;

pub struct UnixPtyMaster {
    fd: OwnedFd,
}

impl UnixPtyMaster {
    /// Descripteur du maître, valide tant que `self` vit.
    pub fn raw_fd(&self) -> RawFd {
        self.fd.as_raw_fd()
    }

    pub fn resize(&self, cols: u16, rows: u16) -> io::Result<()> {
        let ws = libc::winsize {
            ws_row: rows.max(1),
            ws_col: cols.max(1),
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        // SAFETY: `self.fd` est un maître de PTY ouvert, `ws` un winsize valide.
        #[allow(clippy::cast_lossless)]
        let rc = unsafe { libc::ioctl(self.fd.as_raw_fd(), libc::TIOCSWINSZ as _, &ws) };
        if rc < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

pub struct UnixPtyChild {
    pid: libc::pid_t,
}

impl UnixPtyChild {
    pub fn pid(&self) -> libc::pid_t {
        self.pid
    }

    /// Attend la fin de l'enfant : `(code, signal)`, `signal` à 0 pour une
    /// sortie normale.
    pub fn wait(self) -> (i32, i32) {
        let mut status: libc::c_int = 0;
        loop {
            // SAFETY: `self.pid` est notre enfant direct, issu de `fork()`.
            let rc = unsafe { libc::waitpid(self.pid, &mut status, 0) };
            if rc < 0 {
                if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return (1, 0);
            }
            if let Some(exit) = decode(status) {
                return exit;
            }
            // Arrêté ou repris : on attend encore, pas de zombie.
        }
    }

    /// Comme [`UnixPtyChild::wait`], sans attendre : `None` si l'enfant vit.
    pub fn try_wait(&self) -> Option<(i32, i32)> {
        let mut status: libc::c_int = 0;
        // SAFETY: `self.pid` est notre enfant direct, issu de `fork()`.
        let rc = unsafe { libc::waitpid(self.pid, &mut status, libc::WNOHANG) };
        if rc == self.pid { decode(status) } else { None }
    }
}

fn decode(status: libc::c_int) -> Option<(i32, i32)> {
    if libc::WIFEXITED(status) {
        Some((libc::WEXITSTATUS(status), 0))
    } else if libc::WIFSIGNALED(status) {
        Some((0, libc::WTERMSIG(status)))
    } else {
        None
    }
}

pub struct UnixPtySpawnConfig<'a> {
    pub file: &'a str,
    pub args: &'a [String],
    pub cwd: Option<&'a str>,
    pub env: Option<&'a [(String, String)]>,
    pub cols: u16,
    pub rows: u16,
}

pub struct UnixPtySpawned {
    pub master: UnixPtyMaster,
    pub writer_file: File,
    pub reader_file: File,
    pub child: UnixPtyChild,
}

fn set_cloexec(fd: RawFd) {
    // SAFETY: `fd` est un descripteur tout juste créé, possédé par l'appelant.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFD);
        if flags >= 0 {
            let _ = libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC);
        }
    }
}

/// Duplique `fd` avec `FD_CLOEXEC` et `O_NONBLOCK` (drapeau partagé par toutes
/// les copies du maître).
fn dup_nonblocking_cloexec(fd: RawFd) -> io::Result<File> {
    // SAFETY: duplique un maître de PTY ouvert, `FD_CLOEXEC` posé atomiquement.
    let dup_fd = unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 0) };
    if dup_fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: lecture et mise à jour des drapeaux de notre propre copie.
    let flags = unsafe { libc::fcntl(dup_fd, libc::F_GETFL) };
    if flags >= 0 {
        // SAFETY: `O_NONBLOCK` sur notre propre descripteur.
        let _ = unsafe { libc::fcntl(dup_fd, libc::F_SETFL, flags | libc::O_NONBLOCK) };
    }
    // SAFETY: `dup_fd` est neuf et n'appartient qu'à nous.
    Ok(unsafe { File::from_raw_fd(dup_fd) })
}

fn enable_pty_iutf8(fd: RawFd) {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        // SAFETY: `termios` est une structure C simple, remplie par `tcgetattr`.
        let mut termios: libc::termios = unsafe { std::mem::zeroed() };
        // SAFETY: `fd` est notre maître de PTY ouvert.
        if unsafe { libc::tcgetattr(fd, &mut termios) } == 0 {
            termios.c_iflag |= libc::IUTF8;
            // SAFETY: applique `IUTF8` à notre maître de PTY.
            let _ = unsafe { libc::tcsetattr(fd, libc::TCSANOW, &termios) };
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let _ = fd;
}

fn build_unix_env_pairs(
    env: Option<&[(String, String)]>,
    cwd: Option<&str>,
) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = match env {
        Some(custom) => custom.to_vec(),
        // `vars()` paniquerait sur une variable non UTF-8 : on l'ignore.
        None => std::env::vars_os()
            .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
            .collect(),
    };

    let set_var = |pairs: &mut Vec<(String, String)>, key: &str, value: String| {
        if let Some(existing) = pairs.iter_mut().rev().find(|(k, _)| k == key) {
            existing.1 = value;
        } else {
            pairs.push((key.to_string(), value));
        }
    };

    let term = pairs
        .iter()
        .rev()
        .find(|(k, _)| k == "TERM")
        .map(|(_, v)| v.as_str())
        .filter(|v| !v.is_empty())
        .unwrap_or("xterm-256color")
        .to_string();
    set_var(&mut pairs, "TERM", term);

    if let Some(cwd_val) = cwd.filter(|c| !c.is_empty()) {
        // Comme node-pty : `$PWD` garde le chemin logique (liens symboliques).
        set_var(&mut pairs, "PWD", cwd_val.to_string());
    }

    // Une seule valeur par clé, la dernière : `environ` compact et déterministe.
    let mut deduped: Vec<(String, String)> = Vec::with_capacity(pairs.len());
    for (k, v) in pairs {
        if k.is_empty() || k.contains('=') || k.contains('\0') || v.contains('\0') {
            continue;
        }
        if let Some(existing) = deduped.iter_mut().find(|(ek, _)| *ek == k) {
            existing.1 = v;
        } else {
            deduped.push((k, v));
        }
    }
    deduped
}

fn build_exec_candidates(
    file: &str,
    env_pairs: &[(String, String)],
) -> Result<Vec<CString>, String> {
    if file.is_empty() {
        return Err("exécutable vide".to_string());
    }
    if file.contains('/') {
        let c = CString::new(file).map_err(|_| format!("'{file}' : octet NUL"))?;
        return Ok(vec![c]);
    }
    let path_val = env_pairs
        .iter()
        .rev()
        .find(|(k, _)| k == "PATH")
        .map(|(_, v)| v.as_str())
        .filter(|v| !v.is_empty())
        .unwrap_or("/usr/bin:/bin");

    let mut out = Vec::new();
    // Entrées absolues seulement : une entrée vide ou relative se résoudrait
    // dans le dossier courant (le projet de l'utilisateur), où un exécutable
    // planté dans un dépôt cloné serait lancé.
    for dir in path_val.split(':').filter(|dir| dir.starts_with('/')) {
        let candidate = if dir.ends_with('/') {
            format!("{dir}{file}")
        } else {
            format!("{dir}/{file}")
        };
        if let Ok(c) = CString::new(candidate) {
            out.push(c);
        }
    }
    if out.is_empty() {
        return Err(format!("'{file}' : aucun candidat dans PATH"));
    }
    Ok(out)
}

fn query_close_fd_limit() -> libc::c_int {
    // Table des descripteurs lue AVANT `fork()` (allouer y est permis) : l'enfant
    // ne parcourt que jusqu'au plus haut descripteur ouvert, pas 65 536 cases.
    #[cfg(target_os = "macos")]
    let fd_dir = "/dev/fd";
    #[cfg(not(target_os = "macos"))]
    let fd_dir = "/proc/self/fd";

    if let Ok(entries) = std::fs::read_dir(fd_dir) {
        let mut highest: libc::c_int = 3;
        for entry in entries.flatten() {
            if let Some(fd) = entry
                .file_name()
                .to_str()
                .and_then(|s| s.parse::<libc::c_int>().ok())
                && fd > highest
            {
                highest = fd;
            }
        }
        return highest.saturating_add(32);
    }

    // SAFETY: `rlimit` est une structure C simple, remplie par `getrlimit`.
    let mut rl: libc::rlimit = unsafe { std::mem::zeroed() };
    // SAFETY: interroger RLIMIT_NOFILE avant `fork` est sans risque.
    if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut rl) } == 0 {
        let cur = rl.rlim_cur.min(65_536);
        return (cur as libc::c_int).max(256);
    }
    4096
}

fn create_cloexec_pipe() -> io::Result<(OwnedFd, OwnedFd)> {
    let mut fds = [0 as libc::c_int; 2];
    #[cfg(target_os = "linux")]
    {
        // SAFETY: `fds` est un tableau de 2 éléments pour `pipe2(2)` atomique.
        if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        // SAFETY: `fds` est un tableau de 2 éléments pour `pipe(2)` (FORK_FD_LOCK tenu).
        if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        set_cloexec(fds[0]);
        set_cloexec(fds[1]);
    }
    // SAFETY: les deux bouts sont neufs et n'appartiennent qu'à nous.
    let read_fd = unsafe { OwnedFd::from_raw_fd(fds[0]) };
    // SAFETY: idem.
    let mut write_fd = unsafe { OwnedFd::from_raw_fd(fds[1]) };
    if write_fd.as_raw_fd() <= 2 {
        // Bout d'écriture des erreurs déplacé au-dessus de 0..=2 : le
        // `dup2(esclave, 0..=2)` de l'enfant ne peut pas l'écraser.
        // SAFETY: `write_fd` est ouvert ; F_DUPFD_CLOEXEC le copie à >= 3.
        let relocated = unsafe { libc::fcntl(write_fd.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 3) };
        if relocated < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `relocated` est une copie neuve qui n'appartient qu'à nous.
        write_fd = unsafe { OwnedFd::from_raw_fd(relocated) };
    }
    Ok((read_fd, write_fd))
}

/// # Safety
/// Enfant après `fork()` seulement ; `err_write_fd` est le bout d'écriture du
/// tube d'erreurs.
#[inline]
unsafe fn write_child_error_and_exit(err_write_fd: RawFd, step: i32, errno: i32) -> ! {
    let mut buf = [0u8; 8];
    buf[0..4].copy_from_slice(&step.to_ne_bytes());
    buf[4..8].copy_from_slice(&errno.to_ne_bytes());
    let mut written = 0usize;
    while written < buf.len() {
        // SAFETY: `write(2)` async-signal-safe sur notre tube d'erreurs, avant `_exit`.
        let n = unsafe {
            libc::write(
                err_write_fd,
                buf.as_ptr().add(written).cast::<libc::c_void>(),
                buf.len() - written,
            )
        };
        if n < 0 {
            // SAFETY: lecture d'errno, async-signal-safe.
            if unsafe { last_errno() } == libc::EINTR {
                continue;
            }
            break;
        }
        if n == 0 {
            break;
        }
        written += n as usize;
    }
    // SAFETY: fin async-signal-safe de l'enfant en échec.
    unsafe { libc::_exit(127) }
}

/// # Safety
/// Lit l'errno du thread courant ; async-signal-safe.
#[inline]
unsafe fn last_errno() -> i32 {
    #[cfg(target_os = "macos")]
    {
        // SAFETY: `__error` rend l'adresse de l'errno du thread.
        unsafe { *libc::__error() }
    }
    #[cfg(target_os = "linux")]
    {
        // SAFETY: `__errno_location` rend l'adresse de l'errno du thread.
        unsafe { *libc::__errno_location() }
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        libc::EIO
    }
}

/// # Safety
/// Enfant après `fork()` seulement : ferme tout descripteur >= 3 sauf
/// `err_write_fd`.
#[inline]
unsafe fn close_extra_fds_post_fork(err_write_fd: RawFd, max_fd: libc::c_int) {
    #[cfg(target_os = "linux")]
    // SAFETY: appels système async-signal-safe dans l'enfant.
    unsafe {
        // `SYS_close_range` brut avec CLOSE_RANGE_CLOEXEC : pas de dépendance à
        // l'enveloppe de la glibc 2.34, et `err_write_fd` reste ouvert jusqu'à
        // un `execve` réussi. Arguments en c_ulong, comme l'ABI des varargs C.
        let rc = libc::syscall(
            libc::SYS_close_range,
            3 as libc::c_ulong,
            libc::c_uint::MAX as libc::c_ulong,
            CLOSE_RANGE_CLOEXEC as libc::c_ulong,
        );
        if rc == 0 {
            return;
        }
        // Noyaux 5.9..5.10 : close_range sans drapeau (fermeture immédiate).
        if err_write_fd > 3 {
            let rc1 = libc::syscall(
                libc::SYS_close_range,
                3 as libc::c_ulong,
                (err_write_fd - 1) as libc::c_ulong,
                0 as libc::c_ulong,
            );
            let rc2 = libc::syscall(
                libc::SYS_close_range,
                (err_write_fd + 1) as libc::c_ulong,
                libc::c_uint::MAX as libc::c_ulong,
                0 as libc::c_ulong,
            );
            if rc1 == 0 && rc2 == 0 {
                return;
            }
        } else if err_write_fd == 3 {
            let rc2 = libc::syscall(
                libc::SYS_close_range,
                4 as libc::c_ulong,
                libc::c_uint::MAX as libc::c_ulong,
                0 as libc::c_ulong,
            );
            if rc2 == 0 {
                return;
            }
        }
    }
    let mut fd = 3;
    while fd < max_fd {
        if fd != err_write_fd {
            // SAFETY: `close(2)` async-signal-safe dans l'enfant.
            let _ = unsafe { libc::close(fd) };
        }
        fd += 1;
    }
}

pub fn spawn_unix_pty(cfg: UnixPtySpawnConfig<'_>) -> Result<UnixPtySpawned, String> {
    let cwd_cstr = match cfg.cwd.filter(|c| !c.is_empty()) {
        Some(cwd) => {
            let meta = std::fs::metadata(cwd).map_err(|err| format!("dossier '{cwd}' : {err}"))?;
            if !meta.is_dir() {
                return Err(format!("'{cwd}' n'est pas un dossier"));
            }
            Some(CString::new(cwd).map_err(|_| format!("dossier '{cwd}' : octet NUL"))?)
        }
        None => None,
    };

    let env_pairs = build_unix_env_pairs(cfg.env, cfg.cwd);
    let exec_candidates = build_exec_candidates(cfg.file, &env_pairs)?;

    let mut argv_cstrs = Vec::with_capacity(1 + cfg.args.len());
    argv_cstrs.push(CString::new(cfg.file).map_err(|_| format!("'{}' : octet NUL", cfg.file))?);
    for arg in cfg.args {
        argv_cstrs.push(
            CString::new(arg.as_str())
                .map_err(|_| format!("'{}' : argument avec octet NUL", cfg.file))?,
        );
    }
    let mut argv_ptrs: Vec<*const libc::c_char> = argv_cstrs.iter().map(|s| s.as_ptr()).collect();
    argv_ptrs.push(std::ptr::null());

    let mut env_cstrs = Vec::with_capacity(env_pairs.len());
    for (k, v) in &env_pairs {
        if let Ok(c) = CString::new(format!("{k}={v}")) {
            env_cstrs.push(c);
        }
    }
    let mut env_ptrs: Vec<*const libc::c_char> = env_cstrs.iter().map(|s| s.as_ptr()).collect();
    env_ptrs.push(std::ptr::null());

    let exec_ptrs: Vec<*const libc::c_char> = exec_candidates.iter().map(|s| s.as_ptr()).collect();
    let cwd_ptr = cwd_cstr.as_ref().map_or(std::ptr::null(), |c| c.as_ptr());

    let mut master_raw: libc::c_int = -1;
    let mut slave_raw: libc::c_int = -1;
    let mut ws = libc::winsize {
        ws_row: cfg.rows.max(1),
        ws_col: cfg.cols.max(1),
        ws_xpixel: 0,
        ws_ypixel: 0,
    };

    let (master_fd, writer_file, reader_file, err_read, err_write, slave_fd, pid) = {
        let _fork_guard = FORK_FD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: `openpty` remplit `master_raw` et `slave_raw` d'après `ws`.
        #[allow(clippy::unnecessary_mut_passed)]
        let openpty_rc = unsafe {
            libc::openpty(
                &mut master_raw,
                &mut slave_raw,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut ws,
            )
        };
        if openpty_rc != 0 {
            return Err(format!("openpty : {}", io::Error::last_os_error()));
        }
        set_cloexec(master_raw);
        set_cloexec(slave_raw);
        // SAFETY: descripteurs neufs, possédés par cette fonction.
        let master_fd = unsafe { OwnedFd::from_raw_fd(master_raw) };
        // SAFETY: idem.
        let slave_fd = unsafe { OwnedFd::from_raw_fd(slave_raw) };

        enable_pty_iutf8(master_fd.as_raw_fd());
        let writer_file = dup_nonblocking_cloexec(master_fd.as_raw_fd())
            .map_err(|err| format!("copie du maître (écriture) : {err}"))?;
        let reader_file = dup_nonblocking_cloexec(master_fd.as_raw_fd())
            .map_err(|err| format!("copie du maître (lecture) : {err}"))?;
        let (err_read, err_write) =
            create_cloexec_pipe().map_err(|err| format!("tube d'erreurs : {err}"))?;

        let master_num = master_fd.as_raw_fd();
        let slave_num = slave_fd.as_raw_fd();
        let err_read_num = err_read.as_raw_fd();
        let err_write_num = err_write.as_raw_fd();
        let max_fd = query_close_fd_limit()
            .max(master_num + 1)
            .max(slave_num + 1)
            .max(err_write_num + 1);

        // SAFETY: toutes les allocations sont faites avant `fork()`. L'enfant
        // n'appelle que des fonctions async-signal-safe avant `execve` ou `_exit(127)`.
        let pid = unsafe { libc::fork() };
        if pid < 0 {
            return Err(format!("fork : {}", io::Error::last_os_error()));
        }

        if pid == 0 {
            // SAFETY: enfant après `fork()` : appels async-signal-safe seulement.
            unsafe {
                let signals = [
                    libc::SIGCHLD,
                    libc::SIGHUP,
                    libc::SIGINT,
                    libc::SIGQUIT,
                    libc::SIGTERM,
                    libc::SIGALRM,
                    libc::SIGPIPE,
                    libc::SIGTSTP,
                    libc::SIGTTIN,
                    libc::SIGTTOU,
                ];
                for sig in signals {
                    libc::signal(sig, libc::SIG_DFL);
                }
                let mut empty_set: libc::sigset_t = std::mem::zeroed();
                libc::sigemptyset(&mut empty_set);
                libc::sigprocmask(libc::SIG_SETMASK, &empty_set, std::ptr::null_mut());

                if libc::setsid() < 0 {
                    write_child_error_and_exit(err_write_num, STEP_SETSID, last_errno());
                }
                #[allow(clippy::cast_lossless)]
                if libc::ioctl(slave_num, libc::TIOCSCTTY as _, 0 as libc::c_int) < 0 {
                    write_child_error_and_exit(err_write_num, STEP_TIOCSCTTY, last_errno());
                }
                for target_fd in 0..=2 {
                    if slave_num == target_fd {
                        // dup2(fd, fd) ne fait rien et garde FD_CLOEXEC : on l'efface.
                        if libc::fcntl(target_fd, libc::F_SETFD, 0) < 0 {
                            write_child_error_and_exit(err_write_num, STEP_DUP2, last_errno());
                        }
                        continue;
                    }
                    loop {
                        if libc::dup2(slave_num, target_fd) >= 0 {
                            break;
                        }
                        let e = last_errno();
                        if e != libc::EINTR {
                            write_child_error_and_exit(err_write_num, STEP_DUP2, e);
                        }
                    }
                }
                if master_num > 2 {
                    let _ = libc::close(master_num);
                }
                if err_read_num > 2 {
                    let _ = libc::close(err_read_num);
                }
                if slave_num > 2 {
                    let _ = libc::close(slave_num);
                }
                close_extra_fds_post_fork(err_write_num, max_fd);

                if !cwd_ptr.is_null() && libc::chdir(cwd_ptr) != 0 {
                    write_child_error_and_exit(err_write_num, STEP_CHDIR, last_errno());
                }

                let mut preferred_errno: i32 = libc::ENOENT;
                for &cand in &exec_ptrs {
                    libc::execve(cand, argv_ptrs.as_ptr(), env_ptrs.as_ptr());
                    let e = last_errno();
                    if preferred_errno == libc::ENOENT
                        || (preferred_errno == libc::ENOTDIR && e != libc::ENOENT)
                    {
                        preferred_errno = e;
                    }
                }
                write_child_error_and_exit(err_write_num, STEP_EXEC, preferred_errno);
            }
        }
        (
            master_fd,
            writer_file,
            reader_file,
            err_read,
            err_write,
            slave_fd,
            pid,
        )
    };

    // Parent : fermer l'esclave et le bout d'écriture du tube, puis lire l'issue de `execve`.
    drop(slave_fd);
    drop(err_write);

    let mut err_buf = [0u8; 8];
    let mut read_total = 0usize;
    while read_total < err_buf.len() {
        // SAFETY: `err_read` est notre bout de lecture du tube d'erreurs.
        let n = unsafe {
            libc::read(
                err_read.as_raw_fd(),
                err_buf.as_mut_ptr().add(read_total).cast::<libc::c_void>(),
                err_buf.len() - read_total,
            )
        };
        if n == 0 {
            break;
        }
        if n < 0 {
            if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                continue;
            }
            break;
        }
        read_total += n as usize;
    }
    drop(err_read);

    if read_total > 0 {
        // L'enfant raté est récolté tout de suite : pas de zombie.
        let mut status: libc::c_int = 0;
        loop {
            // SAFETY: `pid` est notre enfant direct, sorti par `_exit(127)`.
            let rc = unsafe { libc::waitpid(pid, &mut status, 0) };
            if rc >= 0 || io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
                break;
            }
        }
        if read_total < 8 {
            return Err(format!(
                "'{}' : tube d'erreurs tronqué ({read_total} octets)",
                cfg.file
            ));
        }
        let step = i32::from_ne_bytes([err_buf[0], err_buf[1], err_buf[2], err_buf[3]]);
        let errno = i32::from_ne_bytes([err_buf[4], err_buf[5], err_buf[6], err_buf[7]]);
        let os_err = io::Error::from_raw_os_error(errno);
        let stage = match step {
            STEP_SETSID => "setsid",
            STEP_TIOCSCTTY => "TIOCSCTTY",
            STEP_DUP2 => "dup2",
            STEP_CHDIR => "chdir",
            _ => "execve",
        };
        return Err(format!("'{}' ({stage}) : {os_err}", cfg.file));
    }

    // Les `CString` vivent jusqu'ici, au-delà du `fork`.
    drop((argv_cstrs, env_cstrs, exec_candidates, cwd_cstr));

    Ok(UnixPtySpawned {
        master: UnixPtyMaster { fd: master_fd },
        writer_file,
        reader_file,
        child: UnixPtyChild { pid },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_term_and_pwd() {
        let env = build_unix_env_pairs(Some(&[("PATH".into(), "/bin".into())]), Some("/tmp"));
        assert!(
            env.iter()
                .any(|(k, v)| k == "TERM" && v == "xterm-256color")
        );
        assert!(env.iter().any(|(k, v)| k == "PWD" && v == "/tmp"));
    }

    #[test]
    fn rejects_nonexistent_executable_without_leaking_zombie() {
        let res = spawn_unix_pty(UnixPtySpawnConfig {
            file: "/nonexistent/nyris-definitely-missing-binary",
            args: &[],
            cwd: None,
            env: Some(&[("PATH".into(), "/usr/bin:/bin".into())]),
            cols: 80,
            rows: 24,
        });
        let err = res.err().expect("échec attendu");
        assert!(err.contains("execve"), "{err}");
    }

    /// Un leurre exécutable dans le dossier de l'enfant (`./x`) et dans
    /// `rel/x` n'est jamais lancé par une entrée vide ou relative de `PATH`.
    #[test]
    fn path_never_resolves_against_the_current_directory() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("rel")).unwrap();
        for decoy in [dir.path().join("decoy"), dir.path().join("rel/decoy")] {
            std::fs::write(&decoy, "#!/bin/sh\nexit 0\n").unwrap();
            std::fs::set_permissions(&decoy, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let path = |v: &str| [("PATH".to_string(), v.to_string())];
        let only_relative = build_exec_candidates("decoy", &path(":rel")).expect_err("vide");
        assert!(only_relative.contains("aucun candidat"), "{only_relative}");
        let env = path(":/nonexistent:rel");
        assert_eq!(
            build_exec_candidates("decoy", &env).unwrap(),
            [CString::new("/nonexistent/decoy").unwrap()]
        );

        let res = spawn_unix_pty(UnixPtySpawnConfig {
            file: "decoy",
            args: &[],
            cwd: dir.path().to_str(),
            env: Some(&env),
            cols: 80,
            rows: 24,
        });
        assert!(res.is_err(), "leurre lancé");
    }
}
