//! Ports TCP à l'écoute de la machine, avec le processus qui les tient : `lsof` et `ps` sous macOS,
//! `/proc` sous Linux, `netstat -ano` puis l'image du processus sous Windows. Chaque commande par son
//! chemin absolu, 4 s au plus, tuée à l'échéance, sortie lue sur 8 Mio au plus (au-delà : échec du
//! scan). Noms, lignes de commande et chemins sont écrits par le processus : non fiables, plafonnés
//! ici, échappés par l'app ; jamais journalisés.
//!
//! Repris d'Orca (commit aa011193), Copyright (c) 2026 Lovecast Inc., licence MIT (voir
//! `THIRD_PARTY_NOTICES.md` et `LICENSES/Orca-MIT.txt`) : `src/main/ports/
//! local-workspace-platform-port-scanner.ts` (lsof, netstat : adresse distante `0.0.0.0:0` ou
//! `[::]:0`, colonne d'état traduite), `darwin-process-metadata.ts`, `linux-socket-owners.ts`,
//! `src/shared/process-observation/lsof-nonblocking-args.ts` (`-b -w`).

use std::collections::HashMap;
use std::path::PathBuf;

use nyris_protocol::upkeep::{ADDRESS_MAX, COMMAND_MAX, PROCESS_MAX};

/// Durée d'une commande du scanner.
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
const LIMIT: std::time::Duration = std::time::Duration::from_secs(4);
/// Sortie lue d'une commande (ou d'un fichier de `/proc/net`) ; au-delà, le scan échoue.
const OUTPUT_MAX: usize = 8 * 1024 * 1024;
/// `/proc/<pid>/cmdline` lu.
#[cfg(target_os = "linux")]
const CMDLINE_MAX: usize = 64 * 1024;

/// Un port à l'écoute et son processus.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Listener {
    pub(crate) pid: u32,
    pub(crate) port: u16,
    pub(crate) address: String,
    pub(crate) process: String,
    pub(crate) cwd: Option<PathBuf>,
    pub(crate) command: Option<String>,
    pub(crate) image: Option<PathBuf>,
    /// Instant de départ lu **avant** les preuves (nom, dossier courant, commande, image), relu après
    /// par `attributed` : différent ou absent, l'écouteur est écarté (PID réattribué pendant le scan).
    pub(crate) start: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ScanError {
    TimedOut,
    /// Commande absente, en échec, ou sortie au-delà du plafond. Le message ne porte jamais la sortie.
    Failed(String),
}

/// Les `max` premiers octets de `s`, coupés à une frontière UTF-8.
pub(crate) fn cut(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_owned();
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_owned()
}

/// `host:port`, `[v6]:port` ; `*` devient `0.0.0.0`. Port nul refusé.
#[cfg_attr(not(any(target_os = "macos", windows, test)), allow(dead_code))]
fn parse_address(value: &str) -> Option<(String, u16)> {
    let value = value.trim();
    let value = value.strip_suffix("(LISTEN)").unwrap_or(value).trim_end();
    let (host, port) = match value.strip_prefix('[') {
        Some(rest) => {
            let (host, port) = rest.split_once("]:")?;
            (host, port)
        }
        None => value.rsplit_once(':')?,
    };
    let port: u16 = port.parse().ok().filter(|&p| p > 0)?;
    let host = if host == "*" { "0.0.0.0" } else { host };
    Some((host.to_owned(), port))
}

/// Un écouteur par (PID, port) : l'IPv4 et l'IPv6 d'un même serveur fusionnés, l'adresse IPv4 gardée.
/// Textes plafonnés.
fn merge(listeners: Vec<Listener>) -> Vec<Listener> {
    let mut out: Vec<Listener> = Vec::new();
    let mut at: HashMap<(u32, u16), usize> = HashMap::new();
    for mut l in listeners {
        l.address = cut(&l.address, ADDRESS_MAX);
        l.process = cut(&l.process, PROCESS_MAX);
        l.command = l.command.map(|c| cut(c.trim(), COMMAND_MAX));
        match at.get(&(l.pid, l.port)) {
            Some(&i) => {
                if out[i].address.contains(':') && !l.address.contains(':') {
                    out[i].address = l.address;
                }
            }
            None => {
                at.insert((l.pid, l.port), out.len());
                out.push(l);
            }
        }
    }
    out
}

/// `lsof -F pcnT` : `p<pid>`, `c<nom>`, `n<adresse>` ; les autres champs (`f`, `T`) sont ignorés.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn parse_lsof(out: &str) -> Vec<Listener> {
    let mut found = Vec::new();
    let (mut pid, mut process) = (None, String::new());
    for line in out.lines() {
        // Ligne vide ou qui ne commence pas par un caractère ASCII : sautée.
        let Some((tag, value)) = line.split_at_checked(1) else {
            continue;
        };
        match tag {
            "p" => {
                pid = value.parse::<u32>().ok();
                process.clear();
            }
            "c" => process = value.to_owned(),
            "n" => {
                if let (Some(pid), Some((address, port))) = (pid, parse_address(value)) {
                    found.push(Listener {
                        pid,
                        port,
                        address,
                        process: process.clone(),
                        ..Listener::default()
                    });
                }
            }
            _ => {}
        }
    }
    merge(found)
}

/// `lsof -a -p <pids> -d cwd -Fn` : dossier courant de chaque PID.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn parse_lsof_cwd(out: &str) -> HashMap<u32, PathBuf> {
    let mut found = HashMap::new();
    let mut pid = None;
    for line in out.lines() {
        if let Some(v) = line.strip_prefix('p') {
            pid = v.parse::<u32>().ok();
        } else if let (Some(v), Some(p)) = (line.strip_prefix('n'), pid) {
            found.insert(p, PathBuf::from(v));
        }
    }
    found
}

/// `ps -ww -o pid=,command= -p <pids>` : ligne de commande de chaque PID.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn parse_ps(out: &str) -> HashMap<u32, String> {
    out.lines()
        .filter_map(|line| {
            let (pid, command) = line.trim_start().split_once(char::is_whitespace)?;
            Some((pid.parse().ok()?, command.trim().to_owned()))
        })
        .collect()
}

/// Adresse hexadécimale de `/proc/net/tcp{,6}` : mots de 32 bits petit-boutistes.
#[cfg(any(target_os = "linux", test))]
fn proc_address(hex: &str) -> Option<(String, u16)> {
    let (addr, port) = hex.split_once(':')?;
    let port = u16::from_str_radix(port, 16).ok().filter(|&p| p > 0)?;
    let words = (0..addr.len() / 8)
        .map(|i| u32::from_str_radix(addr.get(i * 8..i * 8 + 8)?, 16).ok())
        .collect::<Option<Vec<u32>>>()?;
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    let host = match (addr.len(), bytes.len()) {
        (8, 4) => std::net::Ipv4Addr::from(<[u8; 4]>::try_from(bytes).ok()?).to_string(),
        (32, 16) => std::net::Ipv6Addr::from(<[u8; 16]>::try_from(bytes).ok()?).to_string(),
        _ => return None,
    };
    Some((host, port))
}

/// Lignes à l'écoute (état `0A`) de `/proc/net/tcp{,6}` tenues par `uid` : (port, adresse, inode).
#[cfg(any(target_os = "linux", test))]
pub(crate) fn parse_proc_net(text: &str, uid: u32) -> Vec<(u16, String, u64)> {
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.get(3)? != &"0A" || f.get(7)?.parse::<u32>().ok()? != uid {
                return None;
            }
            let (address, port) = proc_address(f.get(1)?)?;
            let inode: u64 = f.get(9)?.parse().ok().filter(|&i| i > 0)?;
            Some((port, address, inode))
        })
        .collect()
}

/// `netstat -ano` : lignes `TCP` dont l'adresse distante est `0.0.0.0:0` ou `[::]:0` (la colonne d'état
/// est traduite) : (port, adresse, PID).
#[cfg(any(windows, test))]
pub(crate) fn parse_netstat(out: &str) -> Vec<(u16, String, u32)> {
    out.lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.len() < 5
                || !f[0].eq_ignore_ascii_case("TCP")
                || !matches!(f[2], "0.0.0.0:0" | "[::]:0")
            {
                return None;
            }
            let (address, port) = parse_address(f[1])?;
            Some((port, address, f.last()?.parse().ok()?))
        })
        .collect()
}

/// Lance `bin` (chemin absolu) et lit sa sortie, `LIMIT` au plus, tué à l'échéance ou au-delà de
/// `OUTPUT_MAX`. Le code de sortie ne compte pas : `lsof` rend 1 quand rien n'écoute, `ps` quand un
/// PID est parti.
#[cfg(any(target_os = "macos", windows))]
async fn run(bin: &std::path::Path, args: &[&str]) -> Result<String, ScanError> {
    use std::process::Stdio;
    use tokio::io::AsyncReadExt;
    let mut command = tokio::process::Command::new(bin);
    crate::agents::token::scrub_nyris_env_tokio(&mut command);
    let mut child = command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| ScanError::Failed(format!("{} : {e}", bin.display())))?;
    let mut stdout = child.stdout.take().expect("stdout en tube");
    let read = async {
        let mut buf = Vec::new();
        (&mut stdout)
            .take(OUTPUT_MAX as u64 + 1)
            .read_to_end(&mut buf)
            .await?;
        if buf.len() <= OUTPUT_MAX {
            let _ = child.wait().await;
        }
        Ok::<_, std::io::Error>(buf)
    };
    let buf = tokio::time::timeout(LIMIT, read)
        .await
        .map_err(|_| ScanError::TimedOut)?
        .map_err(|e| ScanError::Failed(format!("{} : {e}", bin.display())))?;
    if buf.len() > OUTPUT_MAX {
        return Err(ScanError::Failed(format!(
            "{} : sortie au-delà de {OUTPUT_MAX} octets",
            bin.display()
        )));
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// Les écouteurs TCP de la machine (doublons IPv4 / IPv6 fusionnés). Autre système : aucun.
pub(crate) async fn scan() -> Result<Vec<Listener>, ScanError> {
    #[cfg(target_os = "macos")]
    return macos().await;
    #[cfg(target_os = "linux")]
    return linux().await;
    #[cfg(windows)]
    return windows().await;
    #[allow(unreachable_code)]
    Ok(Vec::new())
}

#[cfg(target_os = "macos")]
async fn macos() -> Result<Vec<Listener>, ScanError> {
    let lsof = std::path::Path::new("/usr/sbin/lsof");
    let out = run(
        lsof,
        &["-nP", "-b", "-O", "-w", "-iTCP", "-sTCP:LISTEN", "-FpcnT"],
    )
    .await?;
    let mut found = parse_lsof(&out);
    if found.is_empty() {
        return Ok(found);
    }
    for l in &mut found {
        l.start = super::identity::start_of(l.pid);
    }
    let mut pids: Vec<u32> = found.iter().map(|l| l.pid).collect();
    pids.sort_unstable();
    pids.dedup();
    let pids = pids
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let cwd = parse_lsof_cwd(
        &run(
            lsof,
            &["-b", "-O", "-w", "-a", "-p", &pids, "-d", "cwd", "-Fn"],
        )
        .await?,
    );
    let ps = std::path::Path::new("/bin/ps");
    let commands = parse_ps(&run(ps, &["-ww", "-o", "pid=,command=", "-p", &pids]).await?);
    for l in &mut found {
        l.cwd = cwd.get(&l.pid).cloned();
        l.command = commands.get(&l.pid).map(|c| cut(c, COMMAND_MAX));
    }
    Ok(found)
}

#[cfg(windows)]
async fn windows() -> Result<Vec<Listener>, ScanError> {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let netstat = PathBuf::from(root).join(r"System32\netstat.exe");
    let rows = parse_netstat(&run(&netstat, &["-ano"]).await?);
    let images = tokio::task::spawn_blocking(move || {
        let mut images: HashMap<u32, (Option<PathBuf>, Option<u64>)> = HashMap::new();
        let found: Vec<Listener> = rows
            .into_iter()
            .map(|(port, address, pid)| {
                // Image et départ sur une même poignée.
                let (image, start) = images
                    .entry(pid)
                    .or_insert_with(|| super::identity::image_and_start(pid))
                    .clone();
                let process = image
                    .as_ref()
                    .and_then(|i| i.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                Listener {
                    pid,
                    port,
                    address,
                    process,
                    image,
                    start,
                    ..Listener::default()
                }
            })
            .collect();
        found
    });
    let found = tokio::time::timeout(LIMIT, images)
        .await
        .map_err(|_| ScanError::TimedOut)?
        .map_err(|e| ScanError::Failed(e.to_string()))?;
    Ok(merge(found))
}

#[cfg(target_os = "linux")]
async fn linux() -> Result<Vec<Listener>, ScanError> {
    // SAFETY: `getuid` n'a pas de précondition.
    let uid = unsafe { libc::getuid() };
    let deadline = std::time::Instant::now() + LIMIT;
    // Un fil bloquant ne se tue pas : il regarde l'échéance lui-même, l'attente la borne aussi.
    // ponytail: une lecture de `/proc` bloquée (état D) garde son fil au-delà de l'échéance ; un par
    // essai, bornés par le recul. Un fil dédié réutilisé si cela compte.
    let work = tokio::task::spawn_blocking(move || linux_blocking(uid, deadline));
    tokio::time::timeout(LIMIT, work)
        .await
        .map_err(|_| ScanError::TimedOut)?
        .map_err(|e| ScanError::Failed(e.to_string()))?
}

/// Les `max` premiers octets de `path` ; `None` si illisible.
#[cfg(target_os = "linux")]
fn read_head(path: &std::path::Path, max: usize) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut buf = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(max as u64)
        .read_to_end(&mut buf)
        .ok()?;
    Some(buf)
}

#[cfg(target_os = "linux")]
fn linux_blocking(uid: u32, deadline: std::time::Instant) -> Result<Vec<Listener>, ScanError> {
    use std::path::Path;
    let mut sockets = Vec::new();
    for file in ["/proc/net/tcp", "/proc/net/tcp6"] {
        let Some(text) = read_head(Path::new(file), OUTPUT_MAX + 1) else {
            continue;
        };
        if text.len() > OUTPUT_MAX {
            return Err(ScanError::Failed(format!(
                "{file} : au-delà de {OUTPUT_MAX} octets"
            )));
        }
        sockets.extend(parse_proc_net(&String::from_utf8_lossy(&text), uid));
    }
    if sockets.is_empty() {
        return Ok(Vec::new());
    }
    let wanted: std::collections::HashSet<u64> = sockets.iter().map(|s| s.2).collect();
    // Inode → PID, par `/proc/<pid>/fd` (seuls nos processus se lisent).
    let mut owner: HashMap<u64, u32> = HashMap::new();
    let procs = std::fs::read_dir("/proc").map_err(|e| ScanError::Failed(e.to_string()))?;
    for entry in procs.flatten() {
        if std::time::Instant::now() > deadline {
            return Err(ScanError::TimedOut);
        }
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|n| n.parse::<u32>().ok())
        else {
            continue;
        };
        let Ok(fds) = std::fs::read_dir(entry.path().join("fd")) else {
            continue;
        };
        for fd in fds.flatten() {
            let Ok(link) = std::fs::read_link(fd.path()) else {
                continue;
            };
            let inode = link
                .to_str()
                .and_then(|l| l.strip_prefix("socket:["))
                .and_then(|l| l.strip_suffix(']'))
                .and_then(|l| l.parse::<u64>().ok());
            if let Some(inode) = inode.filter(|i| wanted.contains(i)) {
                owner.entry(inode).or_insert(pid);
            }
        }
    }
    /// Départ, nom, commande, dossier courant.
    type Meta = (Option<u64>, String, Option<String>, Option<PathBuf>);
    let mut meta: HashMap<u32, Meta> = HashMap::new();
    let mut found = Vec::new();
    for (port, address, inode) in sockets {
        let Some(&pid) = owner.get(&inode) else {
            continue;
        };
        let (start, process, command, cwd) = meta
            .entry(pid)
            .or_insert_with(|| {
                // Départ avant les preuves, relu après (`attributed`).
                let start = super::identity::start_of(pid);
                let dir = PathBuf::from(format!("/proc/{pid}"));
                let comm = read_head(&dir.join("comm"), PROCESS_MAX)
                    .map(|c| String::from_utf8_lossy(&c).trim().to_owned())
                    .unwrap_or_default();
                let command = read_head(&dir.join("cmdline"), CMDLINE_MAX)
                    .map(|c| String::from_utf8_lossy(&c).replace('\0', " "))
                    .filter(|c| !c.trim().is_empty());
                (
                    start,
                    comm,
                    command,
                    std::fs::read_link(dir.join("cwd")).ok(),
                )
            })
            .clone();
        found.push(Listener {
            pid,
            port,
            address,
            process,
            cwd,
            command,
            image: None,
            start,
        });
    }
    Ok(merge(found))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deux processus ; le même port en IPv4 et en IPv6 fusionné ; `*:5173` devient `0.0.0.0`.
    #[test]
    fn lsof_records() {
        let out = "p4242\ncnode\nf21\nn*:5173\nTST=LISTEN\nf22\nn[::1]:5173\nTST=LISTEN\n\
                   p77\ncpython3\nf3\nn127.0.0.1:8000\nTST=LISTEN\nf4\nn[::1]:9000\n";
        let got = parse_lsof(out);
        let rows: Vec<(u32, u16, &str, &str)> = got
            .iter()
            .map(|l| (l.pid, l.port, l.address.as_str(), l.process.as_str()))
            .collect();
        assert_eq!(
            rows,
            [
                (4242, 5173, "0.0.0.0", "node"),
                (77, 8000, "127.0.0.1", "python3"),
                (77, 9000, "::1", "python3"),
            ]
        );
    }

    /// `0A` gardée, `01` sautée, uid étranger sauté, IPv6 `::1` lue.
    #[test]
    fn proc_net_rows() {
        let tcp = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n\
   0: 0100007F:1F40 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 111 1 0 100 0 0 10 0\n\
   1: 0100007F:1F41 0100007F:9C40 01 00000000:00000000 00:00000000 00000000  1000        0 112 1 0 100 0 0 10 0\n\
   2: 00000000:0050 00000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 113 1 0 100 0 0 10 0\n";
        assert_eq!(parse_proc_net(tcp, 1000), [(8000, "127.0.0.1".into(), 111)]);
        let tcp6 = "  sl  local_address                         remote_address                        st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n\
   0: 00000000000000000000000001000000:1435 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 222 1 0 100 0 0 10 0\n";
        assert_eq!(parse_proc_net(tcp6, 1000), [(5173, "::1".into(), 222)]);
    }

    /// Une ligne `ABHÖREN` (Windows allemand) gardée par son adresse distante, une ligne UDP sautée,
    /// `[::]:0` gardée.
    #[test]
    fn netstat_rows() {
        let out = "\r\nAktive Verbindungen\r\n\r\n  Proto  Lokale Adresse  Remoteadresse  Status  PID\r\n\
  TCP    0.0.0.0:3000    0.0.0.0:0    ABHÖREN    4242\r\n\
  TCP    127.0.0.1:50000    127.0.0.1:3000    HERGESTELLT    9\r\n\
  UDP    0.0.0.0:5353    *:*    77\r\n\
  TCP    [::]:3000    [::]:0    ABHÖREN    4242\r\n\
  TCP    [::1]:8080    [::]:0    LISTENING    55\r\n";
        assert_eq!(
            parse_netstat(out),
            [
                (3000, "0.0.0.0".into(), 4242),
                (3000, "::".into(), 4242),
                (8080, "::1".into(), 55),
            ]
        );
    }

    #[test]
    fn ps_and_cwd_rows() {
        let ps = "  4242 node /r/wt/a/server.js --port 3000\n   77 python3 -m http.server\n";
        assert_eq!(
            parse_ps(ps),
            HashMap::from([
                (4242, "node /r/wt/a/server.js --port 3000".to_string()),
                (77, "python3 -m http.server".to_string()),
            ])
        );
        let cwd = "p4242\nfcwd\nn/r/wt/a\np77\nfcwd\nn/tmp\n";
        assert_eq!(
            parse_lsof_cwd(cwd),
            HashMap::from([
                (4242, PathBuf::from("/r/wt/a")),
                (77, PathBuf::from("/tmp"))
            ])
        );
    }

    /// Lignes hostiles (non ASCII en tête, vides, tronquées, très longues) : sautées, jamais de panique,
    /// dans chaque parseur.
    #[test]
    fn hostile_lines_never_panic() {
        let long = "é".repeat(100_000);
        let lines = [
            "élan".to_owned(),
            "é".to_owned(),
            String::new(),
            "p".to_owned(),
            "n".to_owned(),
            "p42\nn".to_owned(),
            "\u{202e}p1".to_owned(),
            format!("c{long}"),
            long.clone(),
            "  TCP".to_owned(),
            "TCP é:é é:0 X é".to_owned(),
            "0: é:é é 0A".to_owned(),
            "0: 0100007:1F40 0 0A 0 0 0 1000 0 é".to_owned(),
        ];
        for line in &lines {
            let out = format!("p42\ncnode\n{line}\nn*:80\n{line}\n");
            let got = parse_lsof(&out);
            assert!(got.iter().all(|l| l.pid == 42), "{line:?}");
            let _ = parse_lsof_cwd(&out);
            let _ = parse_ps(&out);
            let _ = parse_netstat(&out);
            let _ = parse_proc_net(&format!("en-tête\n{line}\n"), 1000);
            let _ = parse_address(line);
        }
        assert_eq!(parse_lsof("p42\nélan\nn*:80\n").len(), 1);
    }

    /// Textes écrits par le processus plafonnés (frontière UTF-8) ; `/proc/<pid>/cmdline` lu sur 64 Kio.
    #[test]
    fn scan_output_capped() {
        let long = "é".repeat(COMMAND_MAX);
        let merged = merge(vec![Listener {
            pid: 9,
            port: 1,
            address: "a".repeat(500),
            process: "p".repeat(10_000),
            command: Some(long),
            ..Listener::default()
        }]);
        let l = &merged[0];
        assert_eq!(l.process.len(), PROCESS_MAX);
        assert_eq!(l.address.len(), ADDRESS_MAX);
        let command = l.command.as_deref().unwrap();
        assert!(command.len() <= COMMAND_MAX && command.len() >= COMMAND_MAX - 1);
        assert!(command.chars().all(|c| c == 'é'));
        assert_eq!(cut("aé", 2), "a");
    }
}
