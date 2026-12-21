//! Création d'un pseudo-console Windows (ConPTY de `kernel32`) et lancement de
//! son enfant : création, E/S par tubes anonymes, redimensionnement, sortie.
//!
//! Repris d'Orca, `native/orca-terminal-host/src/windows_conpty.rs` (commit
//! aa011193), Copyright (c) 2026 Lovecast Inc., licence MIT (voir
//! `THIRD_PARTY_NOTICES.md` et `LICENSES/Orca-MIT.txt`). Retiré pour J2c :
//! `conpty.dll` embarquée et repli. Adapté :
//! `windows-sys` au lieu de déclarations FFI à la main, `OwnedHandle` de std ;
//! résolution de l'exécutable durcie (jamais le dossier courant ni une entrée
//! relative de `PATH`, chemin absolu passé en `lpApplicationName`).
//!
//! Job object de chaque enfant (J2c2) : repris d'Orca, même commit et même
//! licence, `windows_conpty.rs` (`is_msys_or_cygwin_shell`, enfant créé
//! suspendu puis repris une fois dans son job) et `process_inspect.rs`
//! (`OwnedWinJobHandle`), relâché à la sortie normale et à la fermeture du
//! terminal comme chez Orca. Adapté : `KILL_ON_JOB_CLOSE` sur le job de chaque
//! PTY tant que l'enfant vit (Orca le pose sur un job de tout l'hôte), job
//! obligatoire.
//!
//! Scripts `.cmd`/`.bat` (J2c2) : repris d'Orca, même commit et même licence,
//! `windows_conpty.rs` (`resolve_comspec`, `quote_cmd_batch_arg`,
//! `build_windows_batch_command_line`). Adapté : `ComSpec` gardé seulement
//! s'il est absolu sur un lecteur, script passé par son chemin résolu.
//!
//! Curseur hérité (J2c2) : Orca crée toujours le pseudo-console avec `dwFlags = 0`.
//! Ici, `PSEUDOCONSOLE_INHERIT_CURSOR` sur demande (shell relancé sur un écran
//! restauré) : la lectrice tourne dès la création et l'émulateur du démon répond à
//! la requête de position.

// Les fonctions pures sont testées sur toutes les plateformes.
#![cfg_attr(not(windows), allow(dead_code))]

use std::path::{Path, PathBuf};

/// Extensions de `PATHEXT` bien formées, sinon `.COM;.EXE;.BAT;.CMD`.
pub fn sanitize_pathext_entries(pathext: Option<&str>) -> Vec<String> {
    let mut out: Vec<String> = pathext
        .unwrap_or_default()
        .split(';')
        .map(str::trim)
        .filter(|e| e.len() >= 2 && e.starts_with('.'))
        .map(String::from)
        .collect();
    if out.is_empty() {
        out = [".COM", ".EXE", ".BAT", ".CMD"].map(String::from).to_vec();
    }
    out
}

/// Script `.cmd`/`.bat` (Win32 ignore les espaces et points finaux).
pub fn is_windows_batch_file(path: &Path) -> bool {
    let name = path.to_string_lossy();
    let name = name
        .trim_end_matches(|c: char| c.is_ascii_whitespace() || c == '.')
        .to_ascii_lowercase();
    name.ends_with(".cmd") || name.ends_with(".bat")
}

/// Dernière valeur de `key` (sans casse) dans `env`.
pub fn env_lookup<'a>(env: &'a [(String, String)], key: &str) -> Option<&'a str> {
    env.iter()
        .rev()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.as_str())
}

/// Chemin absolu de `file` : tel quel s'il est absolu, sinon cherché dans
/// les entrées **absolues** de `path`. Jamais le dossier courant, ni une
/// entrée vide ou relative, ni un nom relatif à séparateur (`.\x`, `bin/x`) :
/// un `cmd.exe` posé dans un dépôt cloné ne doit pas être lancé. Sans
/// extension, essaie celles de `pathext`.
pub fn resolve_executable(
    file: &str,
    path: Option<&str>,
    pathext: Option<&str>,
) -> Option<PathBuf> {
    let exts = sanitize_pathext_entries(pathext);
    let find = |base: &Path| -> Option<PathBuf> {
        if base.extension().is_some() && base.is_file() {
            return Some(base.to_path_buf());
        }
        exts.iter()
            .map(|ext| {
                let mut with_ext = base.as_os_str().to_os_string();
                with_ext.push(ext);
                PathBuf::from(with_ext)
            })
            .find(|p| p.is_file())
    };
    let candidate = Path::new(file);
    if candidate.is_absolute() {
        return find(candidate);
    }
    if file.is_empty() || file.contains(['/', '\\']) || candidate.components().count() != 1 {
        return None;
    }
    std::env::split_paths(path?)
        .filter(|dir| dir.is_absolute())
        .find_map(|dir| find(&dir.join(file)))
}

/// Shell msys ou cygwin (Git Bash, MSYS2, Cygwin) : sa DLL d'exécution est à côté de lui, dans son
/// `usr\bin` ou dans le `usr\bin` du dossier parent. Il demande à sortir du job pour chacun de ses
/// enfants : la sortie lui est refusée, sinon ils survivraient au terminal.
pub fn is_msys_or_cygwin_shell(resolved: &Path) -> bool {
    let has_runtime = |dir: &Path| {
        ["msys-2.0.dll", "cygwin1.dll"]
            .iter()
            .any(|dll| dir.join(dll).is_file())
    };
    let usr_bin = |dir: &Path| dir.join("usr").join("bin");
    resolved.parent().is_some_and(|dir| {
        has_runtime(dir)
            || has_runtime(&usr_bin(dir))
            || dir.parent().is_some_and(|up| has_runtime(&usr_bin(up)))
    })
}

/// Cite un argument selon les règles de `CommandLineToArgvW` / CRT MS.
pub fn quote_windows_arg(arg: &str) -> String {
    if !arg.is_empty()
        && !arg
            .chars()
            .any(|c| matches!(c, ' ' | '\t' | '\n' | '\x0b' | '"'))
    {
        return arg.to_string();
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        if ch == '\\' {
            backslashes += 1;
        } else if ch == '"' {
            out.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
            out.push('"');
            backslashes = 0;
        } else {
            out.extend(std::iter::repeat_n('\\', backslashes));
            backslashes = 0;
            out.push(ch);
        }
    }
    out.extend(std::iter::repeat_n('\\', backslashes * 2));
    out.push('"');
    out
}

/// `cmd.exe` quand `ComSpec` manque ou n'est pas absolu.
pub const DEFAULT_COMSPEC: &str = r"C:\Windows\System32\cmd.exe";

/// Interpréteur des scripts `.cmd`/`.bat` : `value` (`ComSpec`) s'il est absolu sur un lecteur
/// (`X:\` ou `X:/`), sinon `DEFAULT_COMSPEC`. Ni un chemin relatif (cherché dans le dossier
/// courant), ni un partage réseau. Test à la main : `Path::is_absolute` ne connaît pas les lecteurs
/// hors de Windows, où la fonction est aussi testée.
pub fn comspec(value: Option<&str>) -> String {
    let value = value.map(str::trim).unwrap_or_default();
    match value.as_bytes() {
        [drive, b':', b'\\' | b'/', ..] if drive.is_ascii_alphabetic() => value.to_owned(),
        _ => DEFAULT_COMSPEC.to_owned(),
    }
}

/// Cite un argument pour `cmd.exe /d /s /v:off /c "…"`. cmd.exe n'a aucun échappement sûr de `"`
/// entre guillemets (`\"` les ferme : CVE-2024-24576) et développe `%VAR%` même entre guillemets :
/// `"` et `%` sont refusés, comme CR, LF et NUL. Les autres métacaractères (`& | < > ^ ( ) !`…)
/// restent inertes entre guillemets (`/v:off` : `!` non plus). Les délimiteurs de cmd.exe (espace,
/// tabulation, VT, FF, `;`, `,`, `=`) sont cités aussi.
fn quote_batch_arg(arg: &str) -> Result<String, String> {
    if arg.contains(['\r', '\n', '\0']) {
        return Err("argument de script .cmd/.bat avec CR, LF ou NUL".into());
    }
    if arg.contains(['"', '%']) {
        return Err(format!(
            "argument de script .cmd/.bat avec '\"' ou '%', impossible à passer sûrement à cmd.exe : {arg}"
        ));
    }
    let plain = !arg.is_empty()
        && !arg.chars().any(|c| {
            matches!(
                c,
                ' ' | '\t'
                    | '\x0b'
                    | '\x0c'
                    | '&'
                    | '|'
                    | '<'
                    | '>'
                    | '('
                    | ')'
                    | '^'
                    | ';'
                    | ','
                    | '='
                    | '!'
            )
        });
    if plain {
        return Ok(arg.to_owned());
    }
    // Barres obliques inverses finales doublées : un analyseur CRT en aval ne lit pas `\"`.
    let trailing = arg.bytes().rev().take_while(|&b| b == b'\\').count();
    Ok(format!("\"{arg}{}\"", "\\".repeat(trailing)))
}

/// Ligne de commande de `CreateProcessW` pour le script `script` (chemin résolu, absolu) : `cmd.exe`
/// le lance par `<comspec> /d /s /v:off /c ""<script>" <arguments cités>"` (`/d` : sans AutoRun,
/// `/s` : seuls les guillemets extérieurs sont retirés). Refusé si un argument ou le chemin du
/// script ne peut pas être cité sûrement (`"`, `%`, `!` dans le chemin, CR, LF, NUL).
pub fn batch_command_line(comspec: &str, script: &Path, args: &[String]) -> Result<String, String> {
    let script = script
        .to_str()
        .ok_or("chemin de script .cmd/.bat non UTF-8")?;
    if script.contains(['\r', '\n', '\0', '"', '%', '!']) {
        return Err(format!(
            "chemin de script .cmd/.bat avec un caractère de contrôle, '\"', '%' ou '!' : {script}"
        ));
    }
    let mut inner = format!("\"{script}\"");
    for arg in args {
        inner.push(' ');
        inner.push_str(&quote_batch_arg(arg)?);
    }
    Ok(format!(
        "{} /d /s /v:off /c \"{inner}\"",
        quote_windows_arg(comspec)
    ))
}

/// Ligne de commande de `CreateProcessW`.
pub fn build_windows_command_line(program: &str, args: &[String]) -> String {
    let mut cmd = quote_windows_arg(program);
    for arg in args {
        cmd.push(' ');
        cmd.push_str(&quote_windows_arg(arg));
    }
    cmd
}

/// Environnement de l'enfant : `custom`, ou celui de l'hôte ; `TERM` vaut
/// `xterm-256color` s'il est absent ou vide.
pub fn env_pairs(custom: Option<&[(String, String)]>) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = match custom {
        Some(custom) => custom.to_vec(),
        // Une variable non UTF-8 est ignorée.
        None => std::env::vars_os()
            .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
            .collect(),
    };
    let has_term = pairs
        .iter()
        .rev()
        .find(|(k, _)| k.eq_ignore_ascii_case("TERM"))
        .is_some_and(|(_, v)| !v.is_empty());
    if !has_term {
        pairs.push(("TERM".into(), "xterm-256color".into()));
    }
    pairs
}

/// Bloc d'environnement UTF-16 trié sans casse, une entrée par clé (la
/// dernière), terminé par un double NUL.
pub fn build_windows_env_block(env_pairs: &[(String, String)]) -> Vec<u16> {
    let mut deduped: Vec<(String, String, String)> = Vec::with_capacity(env_pairs.len());
    for (k, v) in env_pairs {
        if k.is_empty() || k.contains('=') || k.contains('\0') || v.contains('\0') {
            continue;
        }
        let upper = k.to_ascii_uppercase();
        if let Some(existing) = deduped.iter_mut().find(|(u, _, _)| *u == upper) {
            existing.1 = k.clone();
            existing.2 = v.clone();
        } else {
            deduped.push((upper, k.clone(), v.clone()));
        }
    }
    deduped.sort_by(|a, b| a.0.cmp(&b.0));

    let mut block = Vec::new();
    for (_, k, v) in deduped {
        block.extend(k.encode_utf16());
        block.push(b'=' as u16);
        block.extend(v.encode_utf16());
        block.push(0);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    block
}

#[cfg(windows)]
pub use win32::*;

#[cfg(windows)]
mod win32 {
    use std::ffi::c_void;
    use std::fs::File;
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::path::Path;
    use std::ptr;

    use windows_sys::Win32::Foundation::{HANDLE, S_OK, WAIT_OBJECT_0};
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
    use windows_sys::Win32::System::Console::{
        COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON, PSEUDOCONSOLE_INHERIT_CURSOR,
        ResizePseudoConsole, SetConsoleCtrlHandler,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_BREAKAWAY_OK,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
        TerminateJobObject,
    };
    use windows_sys::Win32::System::Pipes::CreatePipe;
    use windows_sys::Win32::System::Threading::{
        CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW,
        DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, INFINITE,
        InitializeProcThreadAttributeList, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE,
        PROCESS_INFORMATION, ResumeThread, STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess,
        UpdateProcThreadAttribute, WaitForSingleObject,
    };

    use super::{build_windows_env_block, is_msys_or_cygwin_shell};

    fn coord(cols: u16, rows: u16) -> COORD {
        COORD {
            X: cols.clamp(1, i16::MAX as u16) as i16,
            Y: rows.clamp(1, i16::MAX as u16) as i16,
        }
    }

    /// Le pseudo-console ; le lâcher appelle `ClosePseudoConsole`, qui peut
    /// attendre que la sortie soit lue jusqu'au bout (avant Windows 11 24H2) :
    /// une lectrice doit tourner, ou le tube de sortie être fermé.
    pub struct ConPtyMaster {
        hpc: HPCON,
    }

    impl ConPtyMaster {
        pub fn resize(&self, cols: u16, rows: u16) -> io::Result<()> {
            // SAFETY: `self.hpc` est un pseudo-console vivant, fermé seulement au `Drop`.
            let hr = unsafe { ResizePseudoConsole(self.hpc, coord(cols, rows)) };
            if hr != S_OK {
                return Err(io::Error::other(format!(
                    "ResizePseudoConsole : HRESULT 0x{hr:08x}"
                )));
            }
            Ok(())
        }
    }

    impl Drop for ConPtyMaster {
        fn drop(&mut self) {
            // SAFETY: `ConPtyMaster` possède seul ce pseudo-console.
            unsafe { ClosePseudoConsole(self.hpc) };
        }
    }

    /// Attend la fin du processus ; rend son code de sortie. Une erreur
    /// d'attente ne rend jamais `STILL_ACTIVE` (259) pour un code.
    pub fn wait(process: &OwnedHandle) -> io::Result<u32> {
        let handle = process.as_raw_handle() as HANDLE;
        let mut code = 0;
        // SAFETY: `handle` est un processus ouvert, tenu par `process`.
        unsafe {
            if WaitForSingleObject(handle, INFINITE) != WAIT_OBJECT_0
                || GetExitCodeProcess(handle, &mut code) == 0
            {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(code)
    }

    /// Termine le processus avec `code` ; sans effet s'il a déjà fini.
    pub fn terminate(process: &OwnedHandle, code: u32) -> io::Result<()> {
        let handle = process.as_raw_handle() as HANDLE;
        // SAFETY: `handle` est un processus ouvert, tenu par `process` : son
        // PID ne peut pas être réattribué tant qu'il est ouvert.
        unsafe {
            if TerminateProcess(handle, code) == 0 {
                let error = io::Error::last_os_error();
                if WaitForSingleObject(handle, 0) != WAIT_OBJECT_0 {
                    return Err(error);
                }
            }
        }
        Ok(())
    }

    /// Termine tous les processus du job avec `code` : l'enfant et ses descendants, jamais un
    /// processus étranger (un PID réattribué n'y entre pas). Seulement quand le lancement échoue
    /// après la création du job : fermer un terminal relâche son job (`release_job`).
    pub fn terminate_job(job: &OwnedHandle, code: u32) -> io::Result<()> {
        // SAFETY: `job` est un job ouvert, tenu par l'appelant.
        if unsafe { TerminateJobObject(job.as_raw_handle() as HANDLE, code) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// Limites `flags` (`JOB_OBJECT_LIMIT_*`) du job.
    fn set_limits(job: &OwnedHandle, flags: u32) -> io::Result<()> {
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = flags;
        // SAFETY: `info` est la structure de cette classe, de la taille passée ; `job` est ouvert.
        let ok = unsafe {
            SetInformationJobObject(
                job.as_raw_handle() as HANDLE,
                JobObjectExtendedLimitInformation,
                (&raw const info).cast(),
                size_of_val(&info) as u32,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// Relâche le job à la sortie de l'enfant, ou avant de le fermer (`Kill { tree }`) : sans
    /// `KILL_ON_JOB_CLOSE`, ce qu'il a lancé hors du pseudo-console (`start notepad`, `code .`)
    /// survit à l'oubli du PTY et à l'hôte, comme une tâche `nohup` sous Unix. La sortie du job
    /// (`BREAKAWAY_OK`) reste telle quelle.
    pub fn release_job(job: &OwnedHandle) -> io::Result<()> {
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        // SAFETY: `info` est la structure de cette classe, de la taille passée ; `job` est ouvert.
        let ok = unsafe {
            QueryInformationJobObject(
                job.as_raw_handle() as HANDLE,
                JobObjectExtendedLimitInformation,
                (&raw mut info).cast(),
                size_of_val(&info) as u32,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        set_limits(
            job,
            info.BasicLimitInformation.LimitFlags & !JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        )
    }

    /// Met l'enfant suspendu `process` dans un job neuf, puis le reprend : aucun descendant ne
    /// naît hors du job. Tant que l'enfant vit, le job tue ses processus à la fermeture de sa
    /// dernière poignée, la nôtre (non héritable) : à la mort de l'hôte ; [`release_job`] le
    /// relâche à la sortie de l'enfant et à la fermeture du terminal. Un enfant peut en sortir
    /// sur demande (`CREATE_BREAKAWAY_FROM_JOB`), sauf sous un shell msys ou cygwin, qui la
    /// demande pour tous les siens.
    fn contain(
        process: &OwnedHandle,
        thread: OwnedHandle,
        application: &Path,
    ) -> io::Result<OwnedHandle> {
        // SAFETY: attributs et nom nuls : job anonyme, poignée non héritable.
        let job = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        if job.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: poignée neuve, à nous seuls.
        let job = unsafe { OwnedHandle::from_raw_handle(job) };
        let breakaway = if is_msys_or_cygwin_shell(application) {
            0
        } else {
            JOB_OBJECT_LIMIT_BREAKAWAY_OK
        };
        set_limits(&job, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | breakaway)?;
        // SAFETY: `job`, `process` et `thread` sont ouverts.
        unsafe {
            if AssignProcessToJobObject(
                job.as_raw_handle() as HANDLE,
                process.as_raw_handle() as HANDLE,
            ) == 0
                || ResumeThread(thread.as_raw_handle() as HANDLE) == u32::MAX
            {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(job)
    }

    fn pipe() -> io::Result<(OwnedHandle, OwnedHandle)> {
        let (mut read, mut write): (HANDLE, HANDLE) = (ptr::null_mut(), ptr::null_mut());
        let sa = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: ptr::null_mut(),
            bInheritHandle: 0,
        };
        // SAFETY: `read` et `write` reçoivent deux poignées neuves, non héritables.
        if unsafe { CreatePipe(&mut read, &mut write, &sa, 0) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: poignées neuves dont nous sommes seuls propriétaires.
        unsafe {
            Ok((
                OwnedHandle::from_raw_handle(read),
                OwnedHandle::from_raw_handle(write),
            ))
        }
    }

    /// Liste d'attributs de processus, libérée au `Drop`.
    struct AttrList {
        _backing: Vec<usize>,
        ptr: *mut c_void,
    }

    impl AttrList {
        /// Liste d'un seul attribut : le pseudo-console `hpc`.
        fn pseudoconsole(hpc: HPCON) -> io::Result<AttrList> {
            let mut size = 0;
            // SAFETY: premier appel, qui ne fait que demander la taille requise.
            unsafe { InitializeProcThreadAttributeList(ptr::null_mut(), 1, 0, &mut size) };
            if size == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut backing = vec![0usize; size.div_ceil(size_of::<usize>())];
            let ptr = backing.as_mut_ptr().cast::<c_void>();
            // SAFETY: `backing` est aligné et long d'au moins `size` octets.
            if unsafe { InitializeProcThreadAttributeList(ptr, 1, 0, &mut size) } == 0 {
                return Err(io::Error::last_os_error());
            }
            let list = AttrList {
                _backing: backing,
                ptr,
            };
            // SAFETY: la valeur de cet attribut est le HPCON lui-même, pas son adresse.
            let ok = unsafe {
                UpdateProcThreadAttribute(
                    list.ptr,
                    0,
                    PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
                    hpc as *const c_void,
                    size_of::<HPCON>(),
                    ptr::null_mut(),
                    ptr::null(),
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(list)
        }
    }

    impl Drop for AttrList {
        fn drop(&mut self) {
            // SAFETY: liste initialisée par `InitializeProcThreadAttributeList`.
            unsafe { DeleteProcThreadAttributeList(self.ptr) };
        }
    }

    pub struct ConPtySpawnConfig<'a> {
        /// Exécutable résolu (absolu), passé en `lpApplicationName`.
        pub application: &'a Path,
        /// Ligne de commande complète (`build_windows_command_line` ou
        /// `batch_command_line`).
        pub command_line: &'a str,
        pub cwd: Option<&'a str>,
        pub env: &'a [(String, String)],
        pub cols: u16,
        pub rows: u16,
        /// `PSEUDOCONSOLE_INHERIT_CURSOR` : ConPTY demande la position du curseur
        /// (`ESC[6n` sur la sortie) et l'attend en entrée, au lieu d'effacer
        /// l'écran à sa première peinture. Sans réponse, un appel suivant au
        /// pseudo-console peut bloquer (Microsoft Learn) : la lectrice doit tourner
        /// et le client répondre.
        pub inherit_cursor: bool,
    }

    pub struct ConPtySpawned {
        pub master: ConPtyMaster,
        /// Sortie du pseudo-console.
        pub reader: File,
        /// Entrée du pseudo-console.
        pub writer: File,
        pub process: OwnedHandle,
        pub pid: u32,
        /// Job de l'enfant et de ses descendants ; le fermer les tue, sauf une fois relâché
        /// (`release_job`).
        pub job: OwnedHandle,
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn spawn_conpty(cfg: ConPtySpawnConfig<'_>) -> io::Result<ConPtySpawned> {
        // Déclaré avant les tubes : sur une erreur, nos bouts de tubes sont
        // fermés avant `ClosePseudoConsole`, qui ne peut donc pas attendre une
        // lecture qui ne viendra jamais.
        let master;
        let (pty_in_read, pty_in_write) = pipe()?;
        let (pty_out_read, pty_out_write) = pipe()?;

        let mut hpc: HPCON = 0;
        let flags = if cfg.inherit_cursor {
            PSEUDOCONSOLE_INHERIT_CURSOR
        } else {
            0
        };
        // SAFETY: tubes valides ; `flags` vaut 0 ou `PSEUDOCONSOLE_INHERIT_CURSOR`.
        let hr = unsafe {
            CreatePseudoConsole(
                coord(cfg.cols, cfg.rows),
                pty_in_read.as_raw_handle() as HANDLE,
                pty_out_write.as_raw_handle() as HANDLE,
                flags,
                &mut hpc,
            )
        };
        if hr != S_OK {
            return Err(io::Error::other(format!(
                "CreatePseudoConsole : HRESULT 0x{hr:08x}"
            )));
        }
        master = ConPtyMaster { hpc };
        // Le pseudo-console a dupliqué ses bouts de tubes.
        drop((pty_in_read, pty_out_write));

        let attrs = AttrList::pseudoconsole(hpc)?;
        let application: Vec<u16> = cfg
            .application
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut cmd_line = wide(cfg.command_line);
        let cwd = cfg.cwd.filter(|c| !c.is_empty()).map(wide);
        let env = build_windows_env_block(cfg.env);

        let mut si = STARTUPINFOEXW::default();
        si.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        // Poignées std nulles : l'enfant n'hérite pas de celles de l'hôte, ses
        // E/S vont à CONIN$/CONOUT$ du pseudo-console.
        si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        si.lpAttributeList = attrs.ptr;
        let mut pi = PROCESS_INFORMATION::default();

        // Un hôte lancé avec CREATE_NEW_PROCESS_GROUP ignore Ctrl+C, et ses
        // enfants en héritent : on rétablit le comportement par défaut.
        // SAFETY: un gestionnaire nul ne touche qu'à ce drapeau du processus.
        unsafe { SetConsoleCtrlHandler(None, 0) };
        // SAFETY: tous les pointeurs restent valides pendant l'appel ;
        // `application` est terminée par NUL ; `cmd_line` est modifiable et
        // terminée par NUL, `env` aussi (double NUL).
        let created = unsafe {
            CreateProcessW(
                application.as_ptr(),
                cmd_line.as_mut_ptr(),
                ptr::null(),
                ptr::null(),
                0,
                // Suspendu jusqu'à son entrée dans le job (`contain`).
                EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT | CREATE_SUSPENDED,
                env.as_ptr().cast(),
                cwd.as_ref().map_or(ptr::null(), |c| c.as_ptr()),
                &si.StartupInfo,
                &mut pi,
            )
        };
        drop(attrs);
        if created == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: poignées rendues par `CreateProcessW`, à nous seuls.
        let (process, thread) = unsafe {
            (
                OwnedHandle::from_raw_handle(pi.hProcess),
                OwnedHandle::from_raw_handle(pi.hThread),
            )
        };
        // Jamais repris hors de son job.
        let job = contain(&process, thread, cfg.application).inspect_err(|_| {
            let _ = terminate(&process, 1);
        })?;
        Ok(ConPtySpawned {
            master,
            reader: File::from(pty_out_read),
            writer: File::from(pty_in_write),
            process,
            pid: pi.dwProcessId,
            job,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_command_line_quoting_matches_ms_crt_rules() {
        assert_eq!(
            build_windows_command_line(
                r"C:\Program Files\Git\bin\bash.exe",
                &["-c".into(), r#"echo "hello world" C:\foo\"#.into()]
            ),
            r#""C:\Program Files\Git\bin\bash.exe" -c "echo \"hello world\" C:\foo\\""#
        );
        assert_eq!(
            build_windows_command_line(
                r"C:\Windows\System32\cmd.exe",
                &["/d".into(), "/c".into(), "exit".into(), "0".into()]
            ),
            r"C:\Windows\System32\cmd.exe /d /c exit 0"
        );
        assert_eq!(quote_windows_arg(""), r#""""#);
    }

    #[test]
    fn windows_env_block_dedupes_and_sorts_case_insensitively() {
        let block = build_windows_env_block(&[
            ("Path".into(), r"C:\a".into()),
            ("TERM".into(), "xterm".into()),
            ("PATH".into(), r"C:\b".into()),
            ("alpha".into(), "1".into()),
            ("=C:".into(), r"C:\".into()),
        ]);
        let decoded = String::from_utf16(&block).unwrap();
        assert_eq!(decoded, "alpha=1\0PATH=C:\\b\0TERM=xterm\0\0");
    }

    #[test]
    fn pathext_and_batch_detection() {
        assert_eq!(
            sanitize_pathext_entries(Some(".COM;;.EXE; ;.;BAT;.CMD;")),
            vec![".COM", ".EXE", ".CMD"]
        );
        assert_eq!(sanitize_pathext_entries(None).len(), 4);
        assert!(is_windows_batch_file(Path::new(r"C:\Tools\npm.CMD")));
        assert!(is_windows_batch_file(Path::new(r"C:\Tools\run.bat. ")));
        assert!(!is_windows_batch_file(Path::new(r"C:\Tools\node.exe")));
    }

    /// Un leurre dans le dossier courant (celui du test) n'est jamais trouvé,
    /// même avec `.`, une entrée vide ou un nom relatif ; le vrai l'est dans
    /// une entrée absolue de `PATH`.
    #[test]
    fn resolver_never_searches_the_current_directory() {
        let decoy = tempfile::Builder::new()
            .prefix("nyris-decoy-")
            .suffix(".exe")
            .tempfile_in(".")
            .unwrap();
        let name = decoy
            .path()
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        let stem = name.strip_suffix(".exe").unwrap();
        let bin = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let path = |dirs: &[&Path]| std::env::join_paths(dirs).unwrap().into_string().unwrap();
        let ext = Some(".exe");

        let cwd_only = path(&[Path::new("."), Path::new(""), elsewhere.path()]);
        assert_eq!(resolve_executable(stem, Some(&cwd_only), ext), None);
        assert_eq!(resolve_executable(&name, Some(&cwd_only), ext), None);
        assert_eq!(
            resolve_executable(&format!("./{name}"), Some(&cwd_only), ext),
            None
        );
        assert_eq!(resolve_executable(stem, None, ext), None);

        let real = bin.path().join(&name);
        std::fs::write(&real, b"").unwrap();
        let with_bin = path(&[Path::new("."), elsewhere.path(), bin.path()]);
        assert_eq!(
            resolve_executable(stem, Some(&with_bin), ext),
            Some(real.clone())
        );
        assert_eq!(
            resolve_executable(&name, Some(&with_bin), ext),
            Some(real.clone())
        );

        // Absolu : tel quel s'il existe, extension ajoutée s'il n'en a pas.
        let abs = real.to_str().unwrap();
        assert_eq!(resolve_executable(abs, None, ext), Some(real.clone()));
        let abs_stem = bin.path().join(stem);
        assert_eq!(
            resolve_executable(abs_stem.to_str().unwrap(), None, ext),
            Some(real)
        );
        let missing = bin.path().join("absent.exe");
        assert_eq!(
            resolve_executable(missing.to_str().unwrap(), None, ext),
            None
        );
    }

    /// Les trois dispositions d'Orca : DLL à côté du shell (MSYS2, Cygwin), dans son `usr\bin`
    /// (`git-bash.exe`), dans le `usr\bin` du dossier parent (`bin\bash.exe` de Git for Windows).
    #[test]
    fn is_msys_or_cygwin_shell_detects_dll() {
        let root = tempfile::tempdir().unwrap();
        let dir = |rel: &str| {
            let dir = root.path().join(rel);
            std::fs::create_dir_all(&dir).unwrap();
            dir
        };
        let msys = dir("msys64/usr/bin");
        std::fs::write(msys.join("msys-2.0.dll"), b"").unwrap();
        assert!(is_msys_or_cygwin_shell(&msys.join("bash.exe")));

        let cygwin = dir("cygwin/bin");
        std::fs::write(cygwin.join("cygwin1.dll"), b"").unwrap();
        assert!(is_msys_or_cygwin_shell(&cygwin.join("bash.exe")));

        let git = dir("Git/usr/bin");
        std::fs::write(git.join("msys-2.0.dll"), b"").unwrap();
        assert!(is_msys_or_cygwin_shell(
            &root.path().join("Git/git-bash.exe")
        ));
        assert!(is_msys_or_cygwin_shell(&dir("Git/bin").join("bash.exe")));

        let plain = dir("Windows/System32");
        assert!(!is_msys_or_cygwin_shell(&plain.join("cmd.exe")));
        assert!(!is_msys_or_cygwin_shell(Path::new("cmd.exe")));
    }

    /// Chaque métacaractère de cmd.exe (`&`, `|`, `<`, `>`, `^`) reste entre guillemets ; `"` et `%`,
    /// sans citation sûre (CVE-2024-24576), sont refusés, comme CR, LF et NUL. Le script lui-même
    /// refuse aussi `!`.
    #[test]
    fn batch_args_quoted_safely() {
        let comspec = r"C:\Windows\System32\cmd.exe";
        let script = Path::new(r"C:\Program Files\nodejs\npm.cmd");
        let line = |args: &[&str]| {
            let args: Vec<String> = args.iter().map(|&a| a.into()).collect();
            batch_command_line(comspec, script, &args)
        };
        assert_eq!(
            line(&["run", "a&b", "x|y", r"C:\my dir\"]).unwrap(),
            r#"C:\Windows\System32\cmd.exe /d /s /v:off /c ""C:\Program Files\nodejs\npm.cmd" run "a&b" "x|y" "C:\my dir\\"""#
        );
        // VT et FF : délimiteurs de cmd.exe, comme l'espace.
        for arg in [
            "a&b", "x|y", "a<b", "a>b", "a^b", "a b", "a\x0bb", "a\x0cb", "",
        ] {
            let got = line(&[arg]).unwrap();
            // Cité, puis le guillemet extérieur de `/c "…"`.
            assert!(got.ends_with(&format!(r#" "{arg}"""#)), "{arg} : {got}");
        }
        for arg in [
            r#"a"b"#,
            "%TEMP%",
            "a%b",
            r#"a"&calc.exe"#,
            "a\nb",
            "a\rb",
            "a\0b",
        ] {
            assert!(line(&[arg]).is_err(), "{arg:?} accepté");
        }
        for bad in [r#"C:\a"b.cmd"#, r"C:\a%TEMP%\b.cmd", r"C:\a!PATH!\b.cmd"] {
            assert!(
                batch_command_line(comspec, Path::new(bad), &[]).is_err(),
                "{bad}"
            );
        }
    }

    /// `ComSpec` gardé seulement s'il est absolu (lecteur, puis `\` ou `/`) ; sinon (relatif, vide,
    /// UNC, absent) `C:\Windows\System32\cmd.exe`.
    #[test]
    fn comspec_fallback_when_relative() {
        assert_eq!(comspec(Some(r"D:\Custom\cmd.exe")), r"D:\Custom\cmd.exe");
        assert_eq!(comspec(Some(" d:/tools/cmd.exe ")), "d:/tools/cmd.exe");
        for bad in [
            Some("cmd.exe"),
            Some(r"System32\cmd.exe"),
            Some(r"C:cmd.exe"),
            Some(r"\\serveur\partage\cmd.exe"),
            Some(r"\Windows\cmd.exe"),
            Some(""),
            None,
        ] {
            assert_eq!(comspec(bad), DEFAULT_COMSPEC, "{bad:?}");
        }
    }

    #[test]
    fn term_defaults_to_xterm_256color() {
        let term = |pairs: &[(String, String)]| {
            env_pairs(Some(pairs))
                .into_iter()
                .rev()
                .find(|(k, _)| k.eq_ignore_ascii_case("TERM"))
                .map(|(_, v)| v)
        };
        assert_eq!(term(&[]).as_deref(), Some("xterm-256color"));
        assert_eq!(
            term(&[("term".into(), String::new())]).as_deref(),
            Some("xterm-256color")
        );
        assert_eq!(
            term(&[("Term".into(), "vt100".into())]).as_deref(),
            Some("vt100")
        );
    }
}
