//! Un PTY du pty-host : octets gardés jusqu'à l'accusé, lecture suspendue au
//! plafond de [`CAP`](crate::retention::CAP), écritures bornées sur un thread
//! dédié. Unix : `unix_pty` ; Windows : ConPTY (`windows_conpty`).
//!
//! Idées (sans code copié) de `pty_session.rs` d'Orca, Copyright (c) 2026
//! Lovecast Inc., MIT : écritures bornées à 16 MiB sur un thread, lecture
//! suspendue sous contre-pression (voir `THIRD_PARTY_NOTICES.md`).

use std::sync::atomic::Ordering;
use std::sync::{Condvar, Mutex, MutexGuard};

use nyris_protocol::v1::{self, PtyHostFrame, pty_host_frame::Kind};
use tokio::sync::mpsc::UnboundedSender;

use crate::retention::Retention;

/// Trames vers le client attaché. Sans borne de trames, mais le payload l'est :
/// n'y passent que des octets non accusés (au plus `CAP` = 8 MiB par PTY, la
/// lectrice attend au plafond, `wait_room`) et des réponses, soit au plus
/// nombre de PTY × `CAP`, nombre que le démon plafonne à la création
/// (`terminal_limit`, M9). Jamais d'attente ici : un client qui ne lit plus
/// n'arrête pas la lecture des PTY (sous le verrou de la session, depuis leurs
/// threads). Une borne en trames bouclerait à la reconnexion : la relecture
/// (`attach`) remplit la boîte avant que `write_loop` ne la vide. `write_loop` vide la boîte dans ses
/// propres files (une de contrôle, une par PTY) avant chaque trame : les mêmes trames, au plus
/// fusionnées, donc la même borne.
pub type Outbox = UnboundedSender<PtyHostFrame>;

/// Taille des lectures et des trames `Data`, fusionnées comprises.
pub const CHUNK: usize = 64 * 1024;

pub fn err(code: &str, message: impl Into<String>) -> v1::Err {
    v1::Err {
        code: code.into(),
        message: message.into(),
    }
}

pub struct Session {
    id: String,
    pid: u32,
    state: Mutex<State>,
    /// Réveille la lectrice suspendue au plafond.
    resume: Condvar,
    pty: Pty,
}

struct State {
    cols: u16,
    rows: u16,
    retention: Retention,
    /// Dernier client attaché ; ses envois échouent une fois parti.
    client: Option<Outbox>,
    /// `(code, signal)` une fois l'enfant récolté et la sortie lue jusqu'au bout.
    exit: Option<(i32, i32)>,
    /// Le client a accusé `Exit` et tous les octets : le PTY peut être oublié.
    exit_seen: bool,
    /// Enfant récolté (`waitpid`, ou fin vue par le thread d'attente sous
    /// Windows) : `Kill` n'a plus d'effet.
    reaped: bool,
}

impl Session {
    fn state(&self) -> MutexGuard<'_, State> {
        // Aucune section critique ne panique ; un poison ne laisse rien d'incohérent.
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Rejoue au client tout ce qui n'est pas accusé (puis `Exit` si l'enfant
    /// est sorti) et lui envoie désormais la suite. Sous le même verrou que
    /// la lecture : ni trou ni doublon.
    pub fn attach(&self, client: &Outbox) {
        let mut state = self.state();
        for (offset, data) in state.retention.unacked(CHUNK) {
            let _ = client.send(self.data(offset, data));
        }
        if let Some(exit) = state.exit {
            let _ = client.send(self.exit_frame(exit));
        }
        state.client = Some(client.clone());
    }

    /// `exit_seen` ne compte qu'une fois l'enfant sorti et pour la fin exacte
    /// du flux : plus aucun octet ne viendra.
    pub fn ack(&self, offset: u64, exit_seen: bool) {
        let mut state = self.state();
        if exit_seen && state.exit.is_some() && offset == state.retention.next() {
            state.exit_seen = true;
        }
        state.retention.ack(offset);
        drop(state);
        self.resume.notify_all();
    }

    /// `Exit` et tous les octets accusés par le client : le PTY peut être oublié.
    pub fn done(&self) -> bool {
        self.state().exit_seen
    }

    pub fn info(&self) -> v1::PtyInfo {
        let state = self.state();
        v1::PtyInfo {
            pty_id: self.id.clone(),
            pid: self.pid,
            cols: state.cols.into(),
            rows: state.rows.into(),
            acked_offset: state.retention.acked(),
            next_offset: state.retention.next(),
            exited: state.exit.is_some(),
            exit_code: state.exit.map_or(0, exit_code),
        }
    }

    fn data(&self, offset: u64, data: Vec<u8>) -> PtyHostFrame {
        PtyHostFrame {
            kind: Some(Kind::Data(v1::Data {
                pty_id: self.id.clone(),
                offset,
                data,
            })),
        }
    }

    fn exit_frame(&self, exit: (i32, i32)) -> PtyHostFrame {
        PtyHostFrame {
            kind: Some(Kind::Exit(v1::Exit {
                pty_id: self.id.clone(),
                code: exit_code(exit),
                signal: exit.1,
            })),
        }
    }
}

/// Tué par un signal : 128 + signal, comme un shell.
fn exit_code((code, signal): (i32, i32)) -> i32 {
    if signal > 0 { 128 + signal } else { code }
}

/// Écritures en attente au-delà desquelles `Write` est refusé.
const MAX_PENDING_WRITE: usize = 16 * 1024 * 1024;

fn dims(cols: u32, rows: u32) -> Result<(u16, u16), v1::Err> {
    match (u16::try_from(cols), u16::try_from(rows)) {
        (Ok(cols), Ok(rows)) => Ok((cols, rows)),
        _ => Err(err(
            "bad_request",
            format!("taille {cols}x{rows} hors bornes"),
        )),
    }
}

/// `KEY=VALUE` ; une entrée sans `=` est refusée.
fn parse_env(env: &[String]) -> Result<Vec<(String, String)>, v1::Err> {
    env.iter()
        .map(|kv| match kv.split_once('=') {
            Some((k, v)) => Ok((k.to_owned(), v.to_owned())),
            None => Err(err("bad_request", format!("env sans « = » : {kv:?}"))),
        })
        .collect()
}

impl Session {
    pub fn write(&self, data: Vec<u8>) -> Result<(), v1::Err> {
        let len = data.len();
        let queued = &self.pty.queued;
        if queued.load(Ordering::Acquire) + len > MAX_PENDING_WRITE {
            return Err(err("write_buffer_full", "16 MiB en attente d'écriture"));
        }
        queued.fetch_add(len, Ordering::AcqRel);
        self.pty.input.send(data).map_err(|_| {
            queued.fetch_sub(len, Ordering::AcqRel);
            err("input_closed", "entrée du PTY fermée")
        })
    }

    /// Attend de la place sous le plafond ; rend la place libre.
    fn wait_room(&self) -> usize {
        let mut state = self.state();
        while state.retention.room() == 0 {
            state = self.resume.wait(state).unwrap_or_else(|e| e.into_inner());
        }
        state.retention.room()
    }

    fn push(&self, data: &[u8]) {
        let mut state = self.state();
        let offset = state.retention.next();
        state.retention.push(data);
        if let Some(client) = &state.client {
            let _ = client.send(self.data(offset, data.to_vec()));
        }
    }

    fn exited(&self, exit: (i32, i32)) {
        let mut state = self.state();
        state.exit = Some(exit);
        state.reaped = true;
        if let Some(client) = &state.client {
            let _ = client.send(self.exit_frame(exit));
        }
    }
}

#[cfg(unix)]
pub use unix::Pty;

#[cfg(unix)]
mod unix {
    use std::fs::File;
    use std::io::{self, Read, Write};
    use std::os::fd::AsRawFd;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Condvar, Mutex, mpsc};

    use nyris_protocol::v1;

    use super::{CHUNK, Session, State, dims, err, parse_env};
    use crate::retention::Retention;
    use crate::unix_pty::{UnixPtyChild, UnixPtyMaster, UnixPtySpawnConfig, spawn_unix_pty};

    /// Enfant vivant : on vérifie sa sortie à ce rythme si le PTY reste ouvert
    /// (un processus d'arrière-plan peut garder l'esclave).
    const CHILD_CHECK_MS: i32 = 1000;
    /// Enfant sorti : PTY muet aussi longtemps, la sortie est finie.
    const DRAIN_GRACE_MS: i32 = 100;

    pub struct Pty {
        master: UnixPtyMaster,
        pub(super) input: mpsc::Sender<Vec<u8>>,
        pub(super) queued: Arc<AtomicUsize>,
    }

    /// Lance `spawn.argv` dans un PTY neuf ; la lectrice et l'écrivain
    /// tournent sur leurs threads.
    pub fn spawn(spawn: &v1::Spawn) -> Result<Arc<Session>, v1::Err> {
        let (cols, rows) = dims(spawn.cols, spawn.rows)?;
        let Some((file, args)) = spawn.argv.split_first() else {
            return Err(err("bad_request", "argv vide"));
        };
        let env = parse_env(&spawn.env)?;
        let spawned = spawn_unix_pty(UnixPtySpawnConfig {
            file,
            args,
            cwd: Some(spawn.cwd.as_str()),
            env: (!spawn.env.is_empty()).then_some(env.as_slice()),
            cols,
            rows,
        })
        .map_err(|e| err("spawn_failed", e))?;

        let (input, rx) = mpsc::channel();
        let queued = Arc::new(AtomicUsize::new(0));
        let session = Arc::new(Session {
            id: spawn.pty_id.clone(),
            pid: u32::try_from(spawned.child.pid()).unwrap_or(0),
            state: Mutex::new(State {
                cols,
                rows,
                retention: Retention::default(),
                client: None,
                exit: None,
                exit_seen: false,
                reaped: false,
            }),
            resume: Condvar::new(),
            pty: Pty {
                master: spawned.master,
                input,
                queued: queued.clone(),
            },
        });
        let writer = spawned.writer_file;
        let started = std::thread::Builder::new()
            .name(format!("pty-w-{}", spawn.pty_id))
            .spawn(move || write_loop(writer, rx, queued))
            .and_then(|_| {
                let session = session.clone();
                let (reader, child) = (spawned.reader_file, spawned.child);
                std::thread::Builder::new()
                    .name(format!("pty-r-{}", spawn.pty_id))
                    .spawn(move || {
                        let exit = read_loop(&session, reader, child);
                        session.exited(exit);
                    })
            });
        // ponytail: sans thread, le maître lâché avec `session` envoie SIGHUP à
        // l'enfant, jamais récolté (zombie jusqu'à la sortie de l'hôte).
        started.map_err(|e| err("spawn_failed", format!("thread : {e}")))?;
        Ok(session)
    }

    impl Session {
        pub fn resize(&self, cols: u32, rows: u32) -> Result<(), v1::Err> {
            let (cols, rows) = dims(cols, rows)?;
            self.pty
                .master
                .resize(cols, rows)
                .map_err(|e| err("io", e.to_string()))?;
            let mut state = self.state();
            (state.cols, state.rows) = (cols, rows);
            Ok(())
        }

        /// Processus au premier plan (à défaut l'enfant), son dossier courant et son nom court ;
        /// `cwd` ou `name` vides s'ils sont inconnus. Rien une fois l'enfant récolté : les
        /// numéros ont pu être réattribués.
        pub fn inspect(&self) -> v1::InspectOk {
            use crate::process_inspect::{foreground_pgrp, process_cwd, process_name};
            let state = self.state();
            if state.reaped {
                return v1::InspectOk::default();
            }
            let child = self.pid as i32;
            let pid = foreground_pgrp(self.pty.master.raw_fd()).unwrap_or(child);
            // Chef du groupe sorti (tube dont le premier processus a fini) : le shell.
            let (pid, cwd) = match process_cwd(pid) {
                Some(cwd) => (pid, cwd),
                None => (child, process_cwd(child).unwrap_or_default()),
            };
            v1::InspectOk {
                pid: pid as u32,
                cwd,
                name: process_name(pid).unwrap_or_default(),
            }
        }

        /// `signal` 0 : SIGHUP. `tree` : tout l'arbre du shell (`process_tree::kill`). Sans effet
        /// une fois l'enfant récolté (son PID a pu être réattribué).
        pub fn kill(&self, signal: i32, tree: bool) -> Result<(), v1::Err> {
            let state = self.state();
            if state.reaped {
                return Ok(());
            }
            // `kill(0)` viserait le groupe de l'hôte, `kill(1)` `init`.
            if self.pid <= 1 {
                return Err(err("io", format!("PID invalide : {}", self.pid)));
            }
            let signal = if signal == 0 { libc::SIGHUP } else { signal };
            if tree {
                let foreground = crate::process_inspect::foreground_pgrp(self.pty.master.raw_fd());
                return crate::process_tree::kill(self.pid as i32, foreground, signal)
                    .map_err(|e| err("io", e.to_string()));
            }
            // SAFETY: `kill(2)` n'a pas de précondition mémoire. ponytail: entre
            // le retour de `waitpid` et `reaped`, le PID pourrait être réattribué
            // (fenêtre de quelques µs ; un pidfd la fermerait sous Linux).
            if unsafe { libc::kill(self.pid as libc::pid_t, signal) } != 0 {
                return Err(err("io", io::Error::last_os_error().to_string()));
            }
            Ok(())
        }
    }

    /// `poll(2)` d'un seul descripteur ; `None` sur erreur autre qu'EINTR.
    fn poll(fd: i32, events: i16, timeout_ms: i32) -> Option<i16> {
        let mut pfd = libc::pollfd {
            fd,
            events,
            revents: 0,
        };
        loop {
            // SAFETY: `pfd` désigne un descripteur ouvert pour toute la durée de l'appel.
            let rc = unsafe { libc::poll(&mut pfd, 1, timeout_ms) };
            if rc >= 0 {
                return Some(pfd.revents);
            }
            if io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
                return None;
            }
        }
    }

    /// Lit le PTY jusqu'à sa fin, en s'arrêtant au plafond ; rend la sortie
    /// de l'enfant.
    fn read_loop(session: &Session, mut reader: File, child: UnixPtyChild) -> (i32, i32) {
        let fd = reader.as_raw_fd();
        let mut buf = vec![0u8; CHUNK];
        let mut exit = None;
        loop {
            let room = session.wait_room();
            let timeout = if exit.is_some() {
                DRAIN_GRACE_MS
            } else {
                CHILD_CHECK_MS
            };
            let Some(revents) = poll(fd, libc::POLLIN, timeout) else {
                break;
            };
            if revents == 0 {
                if exit.is_some() {
                    break;
                }
                exit = child.try_wait();
                if exit.is_some() {
                    session.state().reaped = true;
                }
                continue;
            }
            match reader.read(&mut buf[..room.min(CHUNK)]) {
                // EOF, ou EIO une fois l'esclave fermé.
                Ok(0) => break,
                Ok(n) => session.push(&buf[..n]),
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
                    ) => {}
                Err(_) => break,
            }
        }
        exit.unwrap_or_else(|| child.wait())
    }

    /// Écrit chaque morceau en entier ; s'arrête quand la session est lâchée
    /// ou que l'entrée du PTY se ferme.
    fn write_loop(mut writer: File, rx: mpsc::Receiver<Vec<u8>>, queued: Arc<AtomicUsize>) {
        let fd = writer.as_raw_fd();
        for chunk in rx {
            let mut offset = 0;
            let ok = loop {
                if offset == chunk.len() {
                    break true;
                }
                match writer.write(&chunk[offset..]) {
                    Ok(0) => break false,
                    Ok(n) => offset += n,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        let hup = libc::POLLHUP | libc::POLLERR | libc::POLLNVAL;
                        match poll(fd, libc::POLLOUT, CHILD_CHECK_MS) {
                            Some(revents) if revents & hup == 0 => {}
                            _ => break false,
                        }
                    }
                    Err(_) => break false,
                }
            };
            queued.fetch_sub(chunk.len(), Ordering::AcqRel);
            if !ok {
                return;
            }
        }
    }
}

#[cfg(unix)]
pub use unix::spawn;

#[cfg(windows)]
pub use windows::{Pty, spawn};

/// ConPTY : une lectrice (sortie jusqu'à EOF), un thread d'attente (fin de
/// l'enfant, puis `ClosePseudoConsole`) et un écrivain. Le pseudo-console de
/// `kernel32` garde la sortie ouverte après la fin de l'enfant : c'est sa
/// fermeture par le thread d'attente qui amène l'EOF de la lectrice.
#[cfg(windows)]
mod windows {
    use std::fs::File;
    use std::io::{self, Read, Write};
    use std::os::windows::io::OwnedHandle;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Condvar, Mutex, MutexGuard, mpsc};
    use std::time::Duration;

    use nyris_protocol::v1;

    use super::{CHUNK, Session, State, dims, err, parse_env};
    use crate::retention::Retention;
    use crate::windows_conpty::{
        ConPtyMaster, ConPtySpawnConfig, batch_command_line, build_windows_command_line, comspec,
        env_lookup, env_pairs, is_windows_batch_file, release_job, resolve_executable,
        spawn_conpty, terminate, terminate_job, wait,
    };

    /// Code de sortie d'un enfant terminé par `Kill` (Windows n'a pas de signaux).
    const KILLED_EXIT_CODE: u32 = 1;
    /// Attente au plus d'un redimensionnement par le serveur (voir [`Session::resize`]).
    const RESIZE_WAIT: Duration = Duration::from_millis(100);

    /// Taille demandée, et où dire le résultat de `ResizePseudoConsole`.
    type ResizeRequest = ((u16, u16), mpsc::Sender<Result<(), String>>);
    type Master = Arc<Mutex<Option<ConPtyMaster>>>;

    pub struct Pty {
        /// `None` une fois le pseudo-console fermé par le thread d'attente.
        master: Master,
        /// Vers le thread qui redimensionne le pseudo-console.
        resize: mpsc::Sender<ResizeRequest>,
        process: OwnedHandle,
        /// Job de l'enfant et de ses descendants, tués à sa fermeture (mort de l'hôte) tant que
        /// l'enfant vit, relâché à sa sortie ou à la fermeture du terminal (`release_job`).
        job: OwnedHandle,
        pub(super) input: mpsc::Sender<Vec<u8>>,
        pub(super) queued: Arc<AtomicUsize>,
    }

    impl Pty {
        fn master(&self) -> MutexGuard<'_, Option<ConPtyMaster>> {
            self.master.lock().unwrap_or_else(|e| e.into_inner())
        }
    }

    /// Lance `spawn.argv` dans un pseudo-console neuf ; lectrice, écrivain et
    /// attente tournent sur leurs threads.
    pub fn spawn(spawn: &v1::Spawn) -> Result<Arc<Session>, v1::Err> {
        let (cols, rows) = dims(spawn.cols, spawn.rows)?;
        let Some((file, args)) = spawn.argv.split_first() else {
            return Err(err("bad_request", "argv vide"));
        };
        let env = parse_env(&spawn.env)?;
        let env = env_pairs((!spawn.env.is_empty()).then_some(env.as_slice()));
        // `PATH` et `PATHEXT` de l'enfant, sinon ceux de l'hôte.
        let var = |key| {
            env_lookup(&env, key)
                .map(String::from)
                .or_else(|| std::env::var(key).ok())
        };
        let Some(application) =
            resolve_executable(file, var("PATH").as_deref(), var("PATHEXT").as_deref())
        else {
            return Err(err("not_found", format!("'{file}' introuvable dans PATH")));
        };
        // `CreateProcessW` ne lance pas un script en `lpApplicationName` : `ComSpec` le lance, avec
        // le chemin résolu du script (jamais `file`, que cmd.exe chercherait d'abord dans le dossier
        // courant).
        let (application, command_line) = if is_windows_batch_file(&application) {
            let comspec = comspec(var("ComSpec").as_deref());
            let line = batch_command_line(&comspec, &application, args)
                .map_err(|e| err("bad_request", e))?;
            (comspec.into(), line)
        } else {
            let line = build_windows_command_line(file, args);
            (application, line)
        };
        let spawned = spawn_conpty(ConPtySpawnConfig {
            application: &application,
            command_line: &command_line,
            cwd: Some(spawn.cwd.as_str()),
            env: &env,
            cols,
            rows,
            inherit_cursor: spawn.inherit_cursor,
        })
        .map_err(|e| err("spawn_failed", format!("'{file}' : {e}")))?;
        let (resize, resizes) = mpsc::channel();
        let master: Master = Arc::new(Mutex::new(Some(spawned.master)));

        let (input, rx) = mpsc::channel();
        let queued = Arc::new(AtomicUsize::new(0));
        let session = Arc::new(Session {
            id: spawn.pty_id.clone(),
            pid: spawned.pid,
            state: Mutex::new(State {
                cols,
                rows,
                retention: Retention::default(),
                client: None,
                exit: None,
                exit_seen: false,
                reaped: false,
            }),
            resume: Condvar::new(),
            pty: Pty {
                master: master.clone(),
                resize,
                process: spawned.process,
                job: spawned.job,
                input,
                queued: queued.clone(),
            },
        });
        let (writer, reader) = (spawned.writer, spawned.reader);
        let id = &spawn.pty_id;
        // L'attente démarre avant la lectrice : si l'enfant finit tout de
        // suite, `ClosePseudoConsole` attend que la lectrice draine (ou que le
        // tube de sortie soit fermé, si elle ne démarre pas).
        let started = std::thread::Builder::new()
            .name(format!("pty-w-{id}"))
            .spawn(move || write_loop(writer, rx, queued))
            .and_then(|_| {
                let id = id.clone();
                std::thread::Builder::new()
                    .name(format!("pty-z-{id}"))
                    .spawn(move || resize_loop(&id, &master, resizes))
            })
            .and_then(|_| {
                let session = session.clone();
                std::thread::Builder::new()
                    .name(format!("pty-x-{id}"))
                    .spawn(move || session.wait_child())
            })
            .and_then(|waiter| {
                let session = session.clone();
                std::thread::Builder::new()
                    .name(format!("pty-r-{id}"))
                    .spawn(move || {
                        read_loop(&session, reader);
                        // L'EOF suit la fermeture du pseudo-console, donc la fin de l'enfant.
                        let code = waiter.join().ok().flatten().unwrap_or(KILLED_EXIT_CODE);
                        session.exited((code as i32, 0));
                    })
            });
        // Sur un échec, `reader` est déjà lâché avec sa fermeture : le
        // `ClosePseudoConsole` de `session` ne peut pas attendre. Seul appel de `TerminateJobObject` :
        // ce job, neuf, n'a rien lancé que l'utilisateur ait vu.
        // ponytail: l'enfant et son job sont terminés, sans `Exit` (aucun client ne l'a vu).
        if let Err(e) = started {
            let _ = terminate_job(&session.pty.job, KILLED_EXIT_CODE);
            return Err(err("spawn_failed", format!("thread : {e}")));
        }
        Ok(session)
    }

    impl Session {
        /// `ResizePseudoConsole` part sur le thread du PTY (`resize_loop`), jamais sur celui du
        /// serveur : il peut attendre conhost (requête de curseur sans réponse encore, avec
        /// `PSEUDOCONSOLE_INHERIT_CURSOR` ; sortie bloquée au plafond). Le serveur l'attend au plus
        /// `RESIZE_WAIT` : d'ordinaire la taille est posée avant la réponse, donc avant les frappes
        /// qui suivent ; sinon `Done` part quand même, la connexion continue (la réponse au curseur
        /// passe) et le thread finit plus tard, la dernière taille gagnant.
        pub fn resize(&self, cols: u32, rows: u32) -> Result<(), v1::Err> {
            let (cols, rows) = dims(cols, rows)?;
            {
                let mut state = self.state();
                (state.cols, state.rows) = (cols, rows);
            }
            let (done, result) = mpsc::channel();
            // Le thread vit autant que `self.pty` : l'envoi n'échoue pas.
            let _ = self.pty.resize.send(((cols, rows), done));
            match result.recv_timeout(RESIZE_WAIT) {
                Ok(Err(e)) => Err(err("io", e)),
                // Posée, dépassée par une taille plus récente, ou encore en cours.
                _ => Ok(()),
            }
        }

        /// Termine l'enfant (code 1) quel que soit `signal`. `tree` (fermeture d'un panneau) :
        /// d'abord le job relâché (`release_job`), comme à une sortie normale ; puis `wait_child`
        /// ferme le pseudo-console, et Windows ferme ses clients console (`CTRL_CLOSE_EVENT`, comme
        /// à la fermeture d'un onglet de Windows Terminal). Ce que le shell a lancé hors de la
        /// console (`start notepad`, `code .`) survit, comme une tâche d'arrière-plan sous Unix et
        /// chez Orca. Seule la mort de l'hôte, shell vivant, tue encore tout le job. Sans effet une
        /// fois l'enfant récolté : son job est déjà relâché.
        pub fn kill(&self, _signal: i32, tree: bool) -> Result<(), v1::Err> {
            // Verrou tenu jusqu'au bout : `wait_child` ne relâche pas le job entre-temps.
            let state = self.state();
            if state.reaped {
                return Ok(());
            }
            // ponytail: relâche impossible (jamais vu) : le shell est fermé quand même, le job
            // garde `KILL_ON_JOB_CLOSE` et ses restes meurent à l'oubli du PTY.
            if tree && let Err(e) = release_job(&self.pty.job) {
                tracing::error!(pty_id = self.id, error = %e, "relâche du job à la fermeture");
            }
            let killed = terminate(&self.pty.process, KILLED_EXIT_CODE);
            drop(state);
            killed.map_err(|e| err("io", e.to_string()))
        }

        /// Attend la fin de l'enfant, puis ferme le pseudo-console (hors
        /// verrou : la fermeture attend que la lectrice draine la sortie, ce
        /// qui peut durer tant que le plafond n'est pas accusé).
        fn wait_child(&self) -> Option<u32> {
            // ponytail: attente impossible (poignée invalide, jamais vu) : le
            // pseudo-console reste ouvert, l'enfant peut être vivant ; `Exit`
            // ne viendra qu'avec un EOF de conhost, code 1.
            let code = wait(&self.pty.process)
                .inspect_err(
                    |e| tracing::error!(pty_id = self.id, error = %e, "attente de l'enfant"),
                )
                .ok()?;
            {
                // Sous le verrou de `kill` : un `Kill { tree }` venu après ne tue plus rien.
                let mut state = self.state();
                state.reaped = true;
                // ponytail: relâche impossible (jamais vu) : les restes du job meurent à l'oubli du PTY.
                if let Err(e) = release_job(&self.pty.job) {
                    tracing::error!(pty_id = self.id, error = %e, "relâche du job");
                }
            }
            let master = self.pty.master().take();
            drop(master);
            Some(code)
        }
    }

    /// Applique les tailles demandées, la dernière seulement si plusieurs attendent (les demandes
    /// dépassées répondent aussitôt : leur expéditeur est lâché). Sous le verrou du pseudo-console :
    /// `wait_child` ne le ferme jamais pendant un `ResizePseudoConsole` ; si celui-ci attend conhost,
    /// seule la fermeture de ce PTY attend avec lui. Fin quand la session est lâchée.
    fn resize_loop(id: &str, master: &Master, resizes: mpsc::Receiver<ResizeRequest>) {
        while let Ok(mut next) = resizes.recv() {
            while let Ok(newer) = resizes.try_recv() {
                next = newer;
            }
            let ((cols, rows), done) = next;
            let master = master.lock().unwrap_or_else(|e| e.into_inner());
            // Pseudo-console déjà fermé (enfant sorti) : rien à faire.
            let result = match &*master {
                Some(master) => master.resize(cols, rows).map_err(|e| e.to_string()),
                None => Ok(()),
            };
            drop(master);
            if let Err(e) = &result {
                tracing::warn!(pty_id = id, error = e, "pseudo-console non redimensionné");
            }
            let _ = done.send(result);
        }
    }

    /// Lit la sortie jusqu'à sa fin, en s'arrêtant au plafond.
    fn read_loop(session: &Session, mut reader: File) {
        let mut buf = vec![0u8; CHUNK];
        loop {
            let room = session.wait_room();
            match reader.read(&mut buf[..room.min(CHUNK)]) {
                // EOF, ou ERROR_BROKEN_PIPE une fois le pseudo-console fermé.
                Ok(0) => break,
                Ok(n) => session.push(&buf[..n]),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
    }

    /// Écrit chaque morceau en entier ; s'arrête quand la session est lâchée
    /// ou que l'entrée du pseudo-console se ferme.
    fn write_loop(mut writer: File, rx: mpsc::Receiver<Vec<u8>>, queued: Arc<AtomicUsize>) {
        for chunk in rx {
            let written = writer.write_all(&chunk);
            queued.fetch_sub(chunk.len(), Ordering::AcqRel);
            if written.is_err() {
                return;
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::time::Duration;

    use super::*;

    /// M9 : un client qui ne lit plus n'arrête jamais la lectrice d'un PTY. Bien plus de trames que la
    /// borne de 1024 écartée (F1), toutes en file, sans attente ; le payload reste sous `CAP`.
    #[test]
    fn push_never_waits_on_unread_outbox() {
        const FRAMES: usize = 10_000;
        let spawn = v1::Spawn {
            pty_id: "muet".into(),
            argv: vec!["sleep".into(), "30".into()],
            cols: 80,
            rows: 24,
            ..Default::default()
        };
        let session = super::spawn(&spawn).unwrap();
        // Receveur gardé, jamais lu.
        let (outbox, rx) = tokio::sync::mpsc::unbounded_channel();
        session.attach(&outbox);
        let pusher = session.clone();
        let (done, finished) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for _ in 0..FRAMES {
                pusher.push(b"x");
            }
            let _ = done.send(());
        });
        let finished = finished.recv_timeout(Duration::from_secs(10)).is_ok();
        let queued = rx.len();
        // Par son PID, sans le verrou de la session : une `push` bloquée le tiendrait.
        // SAFETY: `kill(2)` n'a pas de précondition mémoire ; `sleep`, lancé ici, n'est pas récolté.
        unsafe { libc::kill(session.pid as libc::pid_t, libc::SIGKILL) };
        assert!(finished, "`push` attend un client qui ne lit pas");
        assert_eq!(queued, FRAMES);
    }
}
