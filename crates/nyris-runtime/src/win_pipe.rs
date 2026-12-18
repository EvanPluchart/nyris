//! Identité Windows : utilisateur courant et propriétaire du serveur d'un
//! tube nommé (un tube peut avoir été créé d'abord par un autre utilisateur).

use std::io;
use std::os::windows::io::AsRawHandle;
use std::ptr;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, LocalFree};
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::{
    EqualSid, GetTokenInformation, PSID, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows_sys::Win32::System::Pipes::GetNamedPipeServerProcessId;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};

/// SID de l'utilisateur du processus courant, sous forme `S-1-5-...`.
pub fn current_user_sid() -> io::Result<String> {
    // SAFETY: pseudo-handle du processus courant, toujours valide.
    let user = process_user(unsafe { GetCurrentProcess() })?;
    let mut wide = ptr::null_mut();
    // SAFETY: SID valide tant que `user` vit ; `wide` est libéré plus bas.
    if unsafe { ConvertSidToStringSidW(user.sid(), &mut wide) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `wide` est une chaîne UTF-16 terminée par NUL.
    let sid = unsafe {
        let len = (0..).take_while(|&i| *wide.add(i) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(wide, len))
    };
    // SAFETY: bloc alloué par ConvertSidToStringSidW.
    unsafe { LocalFree(wide.cast()) };
    Ok(sid)
}

/// `true` si le processus serveur du tube (côté client) tourne sous
/// l'utilisateur courant. À vérifier avant d'envoyer un secret au serveur.
pub fn pipe_server_is_current_user(pipe: &impl AsRawHandle) -> io::Result<bool> {
    let mut pid = 0u32;
    // SAFETY: handle de tube valide, emprunté pendant l'appel.
    if unsafe { GetNamedPipeServerProcessId(pipe.as_raw_handle(), &mut pid) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: simple ouverture ; le handle est fermé plus bas.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return Err(io::Error::last_os_error());
    }
    let server = process_user(process);
    // SAFETY: handle ouvert ci-dessus.
    unsafe { CloseHandle(process) };
    // SAFETY: pseudo-handle du processus courant.
    let me = process_user(unsafe { GetCurrentProcess() })?;
    // SAFETY: deux SID valides tant que leurs tampons vivent.
    Ok(unsafe { EqualSid(server?.sid(), me.sid()) } != 0)
}

/// `TOKEN_USER` d'un processus, dans un tampon de u64 (TOKEN_USER contient
/// des pointeurs, alignés sur 8).
struct TokenUserBuf(Vec<u64>);

impl TokenUserBuf {
    fn sid(&self) -> PSID {
        // SAFETY: le système a écrit un TOKEN_USER aligné en tête du tampon.
        unsafe { (*self.0.as_ptr().cast::<TOKEN_USER>()).User.Sid }
    }
}

fn process_user(process: HANDLE) -> io::Result<TokenUserBuf> {
    let mut token: HANDLE = ptr::null_mut();
    // SAFETY: `process` est valide ; `token` reçoit un handle fermé plus bas.
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let user = token_user(token);
    // SAFETY: handle ouvert ci-dessus.
    unsafe { CloseHandle(token) };
    user
}

fn token_user(token: HANDLE) -> io::Result<TokenUserBuf> {
    let mut len = 0u32;
    // SAFETY: appel de dimensionnement, sans tampon ; échoue en donnant `len`.
    unsafe { GetTokenInformation(token, TokenUser, ptr::null_mut(), 0, &mut len) };
    let mut buf = vec![0u64; (len as usize).div_ceil(8)];
    // SAFETY: `buf` mesure au moins `len` octets.
    let ok =
        unsafe { GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), len, &mut len) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(TokenUserBuf(buf))
}
