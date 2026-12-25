//! Persistance des terminaux (spec §5.4, §5.7) : journal, points de reprise, restauration après un
//! `kill -9` du démon (handover) et après un redémarrage simulé de la machine (pty-host et démon tués).
//!
//! Le test lance lui-même pty-host et démon, et ne tue que ces PID-là (`common::Proc`), tout sous son
//! dossier temporaire. Les fichiers abîmés sont écrits au format documenté dans
//! `src/terminals/{journal,checkpoint}.rs`.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use nyris_daemon::db;
use nyris_protocol::v1::{self, ClientKind};
use nyris_runtime::Paths;
use nyris_runtime::client::{Connection, TerminalUpdate, connect};
use nyris_term::{DEFAULT_SCROLLBACK, Emulator};
use tokio::time::{sleep, timeout};

const WAIT: Duration = Duration::from_secs(30);
/// `TermMode::ALT_SCREEN` d'alacritty.
const ALT_SCREEN: u32 = 1 << 12;
#[cfg(windows)]
const ENTER: &str = "\r\n";
#[cfg(unix)]
const ENTER: &str = "\n";
const SEPARATOR: &str = "── Session précédente — ";

/// Dossier temporaire, pty-host et démon lancés par le test, tués par leur PID à la destruction.
struct Home {
    paths: Paths,
    host: Option<common::Proc>,
    daemon: Option<common::Proc>,
    dir: tempfile::TempDir,
}

impl Home {
    fn new() -> Home {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(dir.path().join("home")).unwrap();
        Home {
            paths,
            host: None,
            daemon: None,
            dir,
        }
    }

    /// Pty-host puis démon, comme au premier démarrage.
    async fn start() -> Home {
        let mut home = Home::new();
        home.launch_host().await;
        home.launch_daemon().await;
        home
    }

    async fn launch_host(&mut self) {
        self.host = Some(common::launch_host(&self.paths).await);
    }

    /// Lance le démon (le précédent doit être mort) et attend qu'il réponde.
    async fn launch_daemon(&mut self) {
        self.launch_daemon_with(&[]).await;
    }

    /// Comme [`Home::launch_daemon`], `env` en plus dans son environnement.
    async fn launch_daemon_with(&mut self, env: &[(&str, &str)]) {
        // Shell relancé après un redémarrage : `sh -l`, sans la configuration de l'utilisateur (son
        // `HOME` est le dossier du test).
        let child = Command::new(common::daemon_bin())
            .envs(env.iter().copied())
            .env("NYRIS_HOME", &self.paths.data_dir)
            .env("SHELL", "/bin/sh")
            .env("HOME", &self.paths.data_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        self.daemon = Some(common::Proc(child));
        let deadline = Instant::now() + WAIT;
        while connect(&self.paths, ClientKind::Cli).await.is_err() {
            assert!(Instant::now() < deadline, "démon pas prêt");
            sleep(Duration::from_millis(50)).await;
        }
    }

    /// `kill -9` du démon lancé par le test.
    fn kill_daemon(&mut self) {
        drop(self.daemon.take());
    }

    /// Redémarrage de la machine : pty-host (et donc ses shells) et démon tués.
    fn kill_all(&mut self) {
        self.kill_daemon();
        drop(self.host.take());
    }

    async fn conn(&self) -> Connection {
        connect(&self.paths, ClientKind::Desktop).await.unwrap()
    }

    fn terminal_dir(&self, id: &str) -> PathBuf {
        self.paths.terminals_dir().join(id)
    }

    /// Un dossier de travail à nous, nommé `name`.
    fn workdir(&self, name: &str) -> PathBuf {
        let dir = self.dir.path().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        self.kill_all();
    }
}

fn create(argv: &[&str], cwd: &Path) -> v1::TerminalCreate {
    v1::TerminalCreate {
        argv: argv.iter().map(|&a| a.into()).collect(),
        cwd: cwd.to_string_lossy().into_owned(),
        cols: 80,
        rows: 24,
        ..Default::default()
    }
}

fn shell() -> &'static [&'static str] {
    if cfg!(windows) {
        &["cmd", "/d"]
    } else {
        &["sh"]
    }
}

fn line(text: &str) -> Vec<u8> {
    format!("{text}{ENTER}").into_bytes()
}

/// Instantané servi à un nouvel attachement.
async fn snapshot(conn: &Connection, id: &str) -> v1::TerminalSnapshot {
    let mut stream = conn.terminal_attach(id, 0, 0).await.unwrap();
    match timeout(WAIT, stream.next()).await.unwrap() {
        Some(TerminalUpdate::Snapshot(s)) => *s,
        other => panic!("instantané attendu : {other:?}"),
    }
}

/// Lignes de l'écran actif, historique compris (de la plus ancienne à la plus récente).
fn lines(s: &v1::TerminalSnapshot) -> Vec<String> {
    let grid = if s.modes & ALT_SCREEN != 0 {
        &s.alt
    } else {
        &s.primary
    };
    let grid = grid.clone().unwrap_or_default();
    let text = |r: &v1::Row| r.runs.iter().map(|r| r.text.as_str()).collect::<String>();
    grid.scrollback
        .iter()
        .rev()
        .chain(&grid.rows)
        .map(|r| text(r).trim_end().to_owned())
        .collect()
}

/// Attend qu'un instantané satisfasse `done`, et le rend.
async fn until(
    conn: &Connection,
    id: &str,
    what: &str,
    done: impl Fn(&[String]) -> bool,
) -> v1::TerminalSnapshot {
    let deadline = Instant::now() + WAIT;
    loop {
        let s = snapshot(conn, id).await;
        if done(&lines(&s)) {
            return s;
        }
        assert!(
            Instant::now() < deadline,
            "{what} : pas vu en {WAIT:?}, écran :\n{:#?}",
            lines(&s)
        );
        sleep(Duration::from_millis(100)).await;
    }
}

/// Attend l'invite du shell `id` (dernière ligne non vide finissant par `$`, `#`, `%` ou `>`) : une
/// frappe envoyée avant serait renvoyée en écho avant elle, et sa sortie partagerait la ligne de
/// l'invite (`$ avant`).
async fn ready(conn: &Connection, id: &str) {
    until(conn, id, "invite", |l| {
        l.iter()
            .rfind(|l| !l.is_empty())
            .is_some_and(|l| l.ends_with(['$', '#', '%', '>']))
    })
    .await;
}

fn has(lines: &[String], text: &str) -> bool {
    lines.iter().any(|l| l == text)
}

/// Attend que le terminal `id` soit listé avec un pid (PTY vivant).
async fn until_alive(conn: &Connection, id: &str) {
    let deadline = Instant::now() + WAIT;
    loop {
        let listed = conn.terminal_list().await.unwrap();
        if let Some(t) = listed.iter().find(|t| t.terminal_id == id) {
            assert!(!t.exited, "{t:?}");
            if t.pid != 0 {
                return;
            }
        }
        assert!(Instant::now() < deadline, "{id} pas vivant : {listed:?}");
        sleep(Duration::from_millis(50)).await;
    }
}

// --- Fichiers écrits à la main, au format du démon ---

fn frame(seq: u64, offset: u64, data: &[u8]) -> Vec<u8> {
    let mut f = (data.len() as u32).to_le_bytes().to_vec();
    f.extend_from_slice(&seq.to_le_bytes());
    f.extend_from_slice(&offset.to_le_bytes());
    f.extend_from_slice(data);
    f
}

/// Trames de données lisibles d'un journal (`(offset, data)`, redimensionnements sautés) et la longueur
/// que couvrent toutes ses trames lisibles.
fn frames(bytes: &[u8]) -> (Vec<(u64, Vec<u8>)>, usize) {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(h) = bytes.get(at..at + 20) {
        let len = u32::from_le_bytes(h[..4].try_into().unwrap());
        let size = (len & !(1 << 31)) as usize;
        let Some(data) = bytes.get(at + 20..at + 20 + size) else {
            break;
        };
        if len & (1 << 31) == 0 {
            let offset = u64::from_le_bytes(h[12..20].try_into().unwrap());
            out.push((offset, data.to_vec()));
        }
        at += 20 + size;
    }
    (out, at)
}

fn checkpoint(text: &str, offset: u64, next_seq: u64) -> Vec<u8> {
    let mut emu = Emulator::new(80, 24, DEFAULT_SCROLLBACK);
    emu.feed(text.as_bytes());
    let mut bytes = offset.to_le_bytes().to_vec();
    bytes.extend_from_slice(&next_seq.to_le_bytes());
    bytes.extend_from_slice(&emu.snapshot().encode());
    bytes
}

/// Un terminal connu en base (dossier de travail `cwd`) dont les fichiers sont `files`.
fn seed(home: &Home, cwd: &Path, files: &[(&str, Vec<u8>)]) -> String {
    let id = uuid::Uuid::now_v7().to_string();
    let db = db::open(&home.paths.db_path).unwrap();
    db.terminal_insert(&id, &cwd.to_string_lossy(), false)
        .unwrap();
    let dir = home.terminal_dir(&id);
    std::fs::create_dir_all(&dir).unwrap();
    for (name, bytes) in files {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    id
}

/// Démarre pty-host et démon sur un terminal semé (PTY absent : redémarrage) ; rend l'écran une fois
/// le séparateur affiché.
async fn restart_seeded(home: &mut Home, id: &str) -> Vec<String> {
    home.launch_host().await;
    home.launch_daemon().await;
    let conn = home.conn().await;
    let s = until(&conn, id, "séparateur", |l| {
        l.iter().any(|l| l.starts_with(SEPARATOR))
    })
    .await;
    lines(&s)
}

/// Queue de journal déchirée (arrêt brutal pendant une écriture) : ignorée à la restauration, puis
/// coupée ; les trames écrites ensuite se relisent.
#[tokio::test]
async fn torn_journal_tail_tolerated() {
    let mut home = Home::start().await;
    let conn = home.conn().await;
    let cwd = home.workdir("torn");
    let id = conn.terminal_create(create(shell(), &cwd)).await.unwrap();
    ready(&conn, &id).await;
    // La ligne tapée (invite comprise) n'est jamais exactement `avant` : seule la sortie compte.
    conn.terminal_input(&id, &line("echo avant")).await.unwrap();
    until(&conn, &id, "avant", |l| has(l, "avant")).await;
    home.kill_daemon();

    let journal = home.terminal_dir(&id).join("journal.bin");
    let mut bytes = std::fs::read(&journal).unwrap();
    let (_, whole) = frames(&bytes);
    assert_eq!(whole, bytes.len(), "journal lisible jusqu'au bout");
    // Une trame de 100 octets dont 5 seulement sont arrivés.
    let mut torn = frame(u64::MAX, 0, &[b'x'; 100]);
    torn.truncate(25);
    bytes.extend_from_slice(&torn);
    std::fs::write(&journal, &bytes).unwrap();

    home.launch_daemon().await;
    let conn = home.conn().await;
    until(&conn, &id, "écran restauré", |l| has(l, "avant")).await;
    conn.terminal_input(&id, &line("echo apres")).await.unwrap();
    until(&conn, &id, "apres", |l| has(l, "apres")).await;
    // Queue coupée, la suite écrite derrière les trames lisibles.
    let bytes = std::fs::read(&journal).unwrap();
    let (records, len) = frames(&bytes);
    assert_eq!(len, bytes.len(), "plus rien d'illisible");
    let data: Vec<u8> = records.iter().flat_map(|r| r.1.clone()).collect();
    let text = String::from_utf8_lossy(&data);
    assert!(text.contains("apres"), "{text:?}");

    // Et un démon relancé relit le tout.
    home.kill_daemon();
    home.launch_daemon().await;
    let conn = home.conn().await;
    until(&conn, &id, "tout relu", |l| {
        has(l, "avant") && has(l, "apres")
    })
    .await;
}

/// Trou de `seq` dans le journal : la relecture s'arrête au trou (point de reprise et trames contiguës
/// d'avant) ; les trames d'avant le point de reprise sont ignorées.
#[tokio::test]
async fn sequence_gap_replays_contiguous_prefix() {
    let mut home = Home::new();
    let cwd = home.workdir("gap");
    let mut journal = frame(3, 90, b"PERIME\r\n");
    journal.extend(frame(5, 100, b"ligne-A\r\n"));
    journal.extend(frame(7, 109, b"ligne-B\r\n"));
    journal.extend(frame(8, 118, b"ligne-C\r\n"));
    let files = [
        ("checkpoint.bin", checkpoint("POINT-DE-REPRISE\r\n", 100, 5)),
        ("journal.bin", journal),
    ];
    let id = seed(&home, &cwd, &files);
    let screen = restart_seeded(&mut home, &id).await;
    assert!(has(&screen, "POINT-DE-REPRISE"), "{screen:#?}");
    assert!(has(&screen, "ligne-A"), "{screen:#?}");
    for absent in ["PERIME", "ligne-B", "ligne-C"] {
        assert!(!has(&screen, absent), "{absent} : {screen:#?}");
    }
}

/// `checkpoint.bin.tmp` à moitié écrit (arrêt pendant un point de reprise) : le précédent sert, et le
/// `.tmp` est remplacé au point de reprise suivant.
#[tokio::test]
async fn torn_checkpoint_keeps_previous() {
    let mut home = Home::new();
    let cwd = home.workdir("tmp");
    let mut half = checkpoint("POINT-NEUF\r\n", 0, 0);
    half.truncate(half.len() / 2);
    let files = [
        ("checkpoint.bin", checkpoint("POINT-VALIDE\r\n", 0, 0)),
        ("checkpoint.bin.tmp", half),
    ];
    let id = seed(&home, &cwd, &files);
    let screen = restart_seeded(&mut home, &id).await;
    assert!(has(&screen, "POINT-VALIDE"), "{screen:#?}");
    assert!(!has(&screen, "POINT-NEUF"), "{screen:#?}");
    // Le séparateur a donné un point de reprise neuf : rien d'autre dans le dossier.
    let mut names: Vec<String> = std::fs::read_dir(home.terminal_dir(&id))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["checkpoint.bin", "journal.bin"]);
}

/// Redémarrage simulé : pty-host et démon tués. Au démarrage suivant, le terminal revient sous le même
/// identifiant : historique, séparateur, puis un shell neuf dans le même dossier.
#[tokio::test]
async fn simulated_reboot_restores_with_separator() {
    let mut home = Home::start().await;
    let conn = home.conn().await;
    let cwd = home.workdir("projet-nyris");
    let id = conn.terminal_create(create(shell(), &cwd)).await.unwrap();
    ready(&conn, &id).await;
    conn.terminal_input(&id, &line("echo historique"))
        .await
        .unwrap();
    until(&conn, &id, "historique", |l| has(l, "historique")).await;
    // Un programme plein écran au moment du redémarrage : le séparateur revient à l'écran principal.
    #[cfg(unix)]
    {
        let alt = "printf '\\033[?1049h\\033[HPLEIN-ECRAN\\n'; sleep 600";
        conn.terminal_input(&id, &line(alt)).await.unwrap();
        until(&conn, &id, "plein écran", |l| has(l, "PLEIN-ECRAN")).await;
    }
    home.kill_all();

    home.launch_host().await;
    home.launch_daemon().await;
    let conn = home.conn().await;
    until_alive(&conn, &id).await;
    let screen = until(&conn, &id, "séparateur", |l| {
        l.iter().any(|l| l.starts_with(SEPARATOR))
    })
    .await;
    let screen = lines(&screen);
    assert!(!has(&screen, "PLEIN-ECRAN"), "{screen:#?}");
    let history = screen.iter().position(|l| l == "historique").unwrap();
    let separator = screen
        .iter()
        .position(|l| l.starts_with(SEPARATOR))
        .unwrap();
    assert!(history < separator, "{screen:#?}");
    // Invite du shell relancé, après le séparateur. Sous Windows : PowerShell.
    ready(&conn, &id).await;
    let pwd = if cfg!(windows) {
        "(Get-Location).Path"
    } else {
        "pwd"
    };
    conn.terminal_input(&id, &line(pwd)).await.unwrap();
    until(&conn, &id, "dossier du shell relancé", |l| {
        l.iter()
            .any(|l| l.ends_with("projet-nyris") && !l.contains(pwd))
    })
    .await;
    let listed = conn.terminal_list().await.unwrap();
    assert_eq!(listed.len(), 1, "{listed:?}");
}

/// Redémarrage simulé avec un document v2 de trois onglets (le 2e scindé, actif, titré ; le 1er
/// épinglé ; le 3e coloré) : disposition rendue telle quelle, mêmes terminaux, réconciliation sans
/// effet, séparateur dans chaque terminal.
#[tokio::test]
async fn tabs_survive_reboot() {
    use nyris_runtime::{layout, tabs};

    let mut home = Home::start().await;
    let conn = home.conn().await;
    let cwd = home.workdir("onglets");
    let mut ids = Vec::new();
    for _ in 0..4 {
        let id = conn.terminal_create(create(shell(), &cwd)).await.unwrap();
        ready(&conn, &id).await;
        ids.push(id);
    }
    let mut doc = tabs::add_tab(None, &ids[0], None, None);
    doc = tabs::add_tab(Some(doc), &ids[1], None, None);
    doc = tabs::add_tab(Some(doc), &ids[3], None, Some("teal"));
    let (first, second) = (doc.tabs[0].id.clone(), doc.tabs[1].id.clone());
    let tab = doc.tab_mut(&second).unwrap();
    tab.tree = layout::add_pane(Some(tab.tree.clone()), &ids[2]);
    doc.set_title(&second, Some("serveur"));
    doc.set_pinned(&first, true);
    doc.activate(&second);
    let json = tabs::to_json_doc(&doc);
    let version = conn.layout_set(&json, None).await.unwrap();
    home.kill_all();

    home.launch_host().await;
    home.launch_daemon().await;
    let conn = home.conn().await;
    for id in &ids {
        until_alive(&conn, id).await;
    }
    let saved = conn.layout_get().await.unwrap();
    assert_eq!(
        (saved.tree_json.as_str(), saved.version),
        (json.as_str(), version)
    );
    let list = conn.terminal_list().await.unwrap();
    let mut listed: Vec<String> = list.iter().map(|t| t.terminal_id.clone()).collect();
    listed.sort();
    let mut expected = ids.clone();
    expected.sort();
    assert_eq!(listed, expected);
    let parsed = tabs::parse_doc(&saved.tree_json).unwrap();
    assert_eq!(parsed.as_ref(), Some(&doc));
    assert_eq!(tabs::reconcile_doc(parsed, &list), (Some(doc), Vec::new()));
    for id in &ids {
        until(&conn, id, "séparateur", |l| {
            l.iter().any(|l| l.starts_with(SEPARATOR))
        })
        .await;
    }
}

/// Banc (spec J4 §5.12) : coût marginal d'un terminal plein dans le démon. `Status.resident_bytes`
/// relu une fois un premier terminal vide lancé (coûts fixes du premier terminal hors mesure), puis
/// après un second, 200 × 50, rempli de 5 000 lignes de 200 caractères ; budget 28 Mio
/// (erratum du contrôleur, J4a T12 : 20 Mio dans la spec).
#[cfg(unix)]
#[tokio::test]
#[ignore = "banc : chiffres au rapport, jamais en CI"]
async fn bench_daemon_memory_per_terminal() {
    let home = Home::start().await;
    let conn = home.conn().await;
    let dir = home.workdir("plein");
    let wide = || {
        let mut t = create(shell(), &dir);
        t.cols = 200;
        t.rows = 50;
        t
    };
    let empty = conn.terminal_create(wide()).await.unwrap();
    ready(&conn, &empty).await;
    let before = settled_memory(&conn).await;
    let id = conn.terminal_create(wide()).await.unwrap();
    ready(&conn, &id).await;
    // Fin signalée par un fichier : aucun instantané demandé pendant le remplissage (son encodage
    // compterait dans la mesure).
    let fill = "i=0; while [ $i -lt 5000 ]; do printf '%0200d\\n' $i; i=$((i+1)); done; : > fini";
    conn.terminal_input(&id, &line(fill)).await.unwrap();
    let deadline = Instant::now() + WAIT;
    while !dir.join("fini").exists() {
        assert!(Instant::now() < deadline, "jamais rempli");
        sleep(Duration::from_millis(100)).await;
    }
    let after = settled_memory(&conn).await;
    let delta = after.saturating_sub(before);
    let cells = (5000 + 50) * 200;
    eprintln!(
        "BANC mémoire du démon, second terminal : {before} → {after} octets, +{:.1} Mio, \
         {:.1} o par cellule ({cells} cellules) (budget 28 Mio)",
        delta as f64 / f64::from(1 << 20),
        delta as f64 / f64::from(cells)
    );
    assert!(delta <= 28 << 20);
}

/// `Status.resident_bytes`, relu toutes les 500 ms jusqu'à ce qu'il ne bouge plus (30 s au plus).
#[cfg(unix)]
async fn settled_memory(conn: &Connection) -> u64 {
    let deadline = Instant::now() + WAIT;
    let mut last = conn.status().await.unwrap().resident_bytes;
    loop {
        sleep(Duration::from_millis(500)).await;
        let now = conn.status().await.unwrap().resident_bytes;
        if now == last || Instant::now() >= deadline {
            return now;
        }
        last = now;
    }
}

/// Redémarrage simulé : le shell relancé, aussitôt la réponse à `List` reçue, attend l'environnement de
/// connexion (ici lent : `.profile` dort 1 s) et le reçoit, jamais celui du démon (`NYRIS_TEST_LEAK`).
#[cfg(unix)]
#[tokio::test]
async fn reborn_shell_gets_login_env() {
    let login = [("NYRIS_LOGIN_ENV", "1"), ("NYRIS_TEST_LEAK", "1")];
    let mut home = Home::new();
    std::fs::create_dir_all(&home.paths.data_dir).unwrap();
    std::fs::write(home.paths.data_dir.join(".profile"), "sleep 1\n").unwrap();
    home.launch_host().await;
    home.launch_daemon_with(&login).await;
    let conn = home.conn().await;
    let cwd = home.workdir("connexion");
    let id = conn.terminal_create(create(shell(), &cwd)).await.unwrap();
    ready(&conn, &id).await;
    home.kill_all();

    home.launch_host().await;
    home.launch_daemon_with(&login).await;
    let conn = home.conn().await;
    until_alive(&conn, &id).await;
    ready(&conn, &id).await;
    conn.terminal_input(&id, &line("echo fuite=${NYRIS_TEST_LEAK-absente}"))
        .await
        .unwrap();
    let screen = until(&conn, &id, "rapport", |l| {
        has(l, "fuite=absente") || has(l, "fuite=1")
    })
    .await;
    let screen = lines(&screen);
    assert!(has(&screen, "fuite=absente"), "{screen:#?}");
}

/// Un terminal sorti n'est pas restauré : sa ligne et son dossier disparaissent au démarrage suivant ;
/// un terminal vivant revient.
#[tokio::test]
async fn exited_terminals_not_restored() {
    let mut home = Home::start().await;
    let conn = home.conn().await;
    let mut events = conn.events();
    let cwd = home.workdir("sortis");
    let exit: &[&str] = if cfg!(windows) {
        &["cmd", "/d", "/c", "exit 3"]
    } else {
        &["sh", "-c", "exit 3"]
    };
    let gone = conn.terminal_create(create(exit, &cwd)).await.unwrap();
    let live = conn.terminal_create(create(shell(), &cwd)).await.unwrap();
    timeout(WAIT, async {
        loop {
            if let Some(v1::event::Kind::TerminalExited(e)) = events.recv().await.unwrap().kind
                && e.terminal_id == gone
            {
                return;
            }
        }
    })
    .await
    .expect("sortie");
    assert!(home.terminal_dir(&gone).is_dir());
    // Oublié (`kill` d'un terminal sorti) : son dossier disparaît aussitôt.
    let forgotten = conn.terminal_create(create(exit, &cwd)).await.unwrap();
    let dir = home.terminal_dir(&forgotten);
    let deadline = Instant::now() + WAIT;
    loop {
        let listed = conn.terminal_list().await.unwrap();
        if listed
            .iter()
            .any(|t| t.terminal_id == forgotten && t.exited)
        {
            break;
        }
        assert!(Instant::now() < deadline, "sortie de {forgotten}");
        sleep(Duration::from_millis(50)).await;
    }
    assert!(dir.is_dir());
    conn.terminal_kill(&forgotten).await.unwrap();
    let deadline = Instant::now() + WAIT;
    while dir.exists() {
        assert!(Instant::now() < deadline, "dossier oublié toujours là");
        sleep(Duration::from_millis(50)).await;
    }
    home.kill_daemon();

    home.launch_daemon().await;
    let conn = home.conn().await;
    until_alive(&conn, &live).await;
    let listed = conn.terminal_list().await.unwrap();
    let ids: Vec<&str> = listed.iter().map(|t| t.terminal_id.as_str()).collect();
    assert_eq!(ids, [live.as_str()]);
    assert!(!home.terminal_dir(&gone).exists());
    assert!(home.terminal_dir(&live).is_dir());
    let rows = db::open(&home.paths.db_path).unwrap().terminals().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, live);
}

/// La disposition (arbre opaque de l'application) survit au démon.
#[tokio::test]
async fn layout_survives_restart() {
    let mut home = Home::start().await;
    let conn = home.conn().await;
    assert_eq!(conn.layout_get().await.unwrap().tree_json, "");
    let tree = r#"{"split":"h","children":[{"leaf":"a"},{"leaf":"b"}]}"#;
    let version = conn.layout_set(tree, None).await.unwrap();
    home.kill_daemon();
    home.launch_daemon().await;
    let saved = home.conn().await.layout_get().await.unwrap();
    assert_eq!((saved.tree_json.as_str(), saved.version), (tree, version));
}

/// `ui.windows` écrit par un client `layout.tabs.v1` (celui de l'app) survit à un redémarrage de la
/// machine (démon et pty-host tués puis relancés) : `LayoutGet` le rend tel quel, même version.
#[tokio::test]
async fn windows_doc_survives_reboot() {
    use nyris_runtime::layout;

    let mut home = Home::start().await;
    let conn = home.conn().await;
    assert!(conn.supports(nyris_protocol::CAP_LAYOUT_TABS));
    let json = r#"{"windows":[{"id":"w-1","kind":"full","space":"","bounds":{"x":0,"y":0,"w":1200,"h":760},"state":"windowed"},{"id":"w-2","kind":"tabs","space":"","active_tab":"t-b","bounds":{"x":80,"y":90,"w":700,"h":500},"state":"fullscreen"}],"focused":"w-2"}"#;
    let version = conn
        .layout_set_in(layout::WINDOWS, json, None)
        .await
        .unwrap();
    home.kill_all();

    home.launch_host().await;
    home.launch_daemon().await;
    let saved = home
        .conn()
        .await
        .layout_get_in(layout::WINDOWS)
        .await
        .unwrap();
    assert_eq!((saved.tree_json.as_str(), saved.version), (json, version));
}

#[cfg(unix)]
mod unix {
    use super::*;

    /// Écriture OSC 52 rejouée depuis le journal après `kill -9` du démon : jamais renvoyée au
    /// client (seules les écritures vécues en direct partent).
    #[tokio::test]
    async fn osc52_not_replayed_on_restore() {
        let mut home = Home::start().await;
        let conn = home.conn().await;
        let cwd = home.workdir("osc52");
        let script =
            r"printf '\033]52;c;dmlldXg=\007'; echo PRET; read x; echo APRES; exec sleep 600";
        let id = conn
            .terminal_create(create(&["sh", "-c", script], &cwd))
            .await
            .unwrap();
        until(&conn, &id, "PRET", |l| has(l, "PRET")).await;

        home.kill_daemon();
        home.launch_daemon().await;
        let conn = home.conn().await;
        until_alive(&conn, &id).await;
        let mut stream = conn.terminal_attach(&id, 80, 24).await.unwrap();
        assert!(matches!(
            timeout(WAIT, stream.next()).await.unwrap(),
            Some(TerminalUpdate::Snapshot(_))
        ));
        // Frappe : cette connexion devient pilote, le terminal avance.
        conn.terminal_input(&id, &line("go")).await.unwrap();
        let mut clipboards = Vec::new();
        loop {
            let Some(TerminalUpdate::Frame(f)) = timeout(WAIT, stream.next()).await.unwrap() else {
                panic!("image attendue");
            };
            clipboards.extend(f.clipboard.clone());
            let text = f.rows.iter().flat_map(|r| &r.row).flat_map(|r| &r.runs);
            if text.into_iter().any(|r| r.text.contains("APRES")) {
                break;
            }
        }
        assert!(clipboards.is_empty(), "{clipboards:?}");
    }

    /// Ce qu'ont affiché les terminaux (journal, points de reprise) et la base restent à l'utilisateur :
    /// dossiers en 0700, fichiers en 0600, même s'ils existaient plus ouverts.
    #[tokio::test]
    async fn persisted_files_are_private() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        let mut home = Home::new();
        let open = std::fs::Permissions::from_mode(0o755);
        std::fs::create_dir_all(home.paths.terminals_dir()).unwrap();
        std::fs::set_permissions(home.paths.terminals_dir(), open.clone()).unwrap();
        std::fs::write(&home.paths.db_path, b"").unwrap();
        std::fs::set_permissions(&home.paths.db_path, open).unwrap();
        home.launch_host().await;
        home.launch_daemon().await;
        let conn = home.conn().await;
        let cwd = home.workdir("projet");
        let id = conn.terminal_create(create(shell(), &cwd)).await.unwrap();
        let dir = home.terminal_dir(&id);
        until_file(&dir.join("checkpoint.bin")).await;
        assert_eq!(mode(&home.paths.terminals_dir()), 0o700);
        assert_eq!(mode(&dir), 0o700);
        for file in ["checkpoint.bin", "journal.bin"] {
            assert_eq!(mode(&dir.join(file)), 0o600, "{file}");
        }
        // Annexes de SQLite (journal de transaction, WAL) : présentes ou non, avec les droits de la base.
        assert_eq!(mode(&home.paths.db_path), 0o600);
        for annex in ["-journal", "-wal", "-shm"] {
            let mut path = home.paths.db_path.as_os_str().to_owned();
            path.push(annex);
            if Path::new(&path).exists() {
                assert_eq!(mode(Path::new(&path)), 0o600, "nyris.db{annex}");
            }
        }
    }

    async fn until_file(path: &Path) {
        let deadline = Instant::now() + WAIT;
        while !path.exists() {
            assert!(Instant::now() < deadline, "{} absent", path.display());
            sleep(Duration::from_millis(20)).await;
        }
    }

    /// Écran à la vim (octets du corpus de `nyris-term`) : écran alternatif, titre empilé, modes,
    /// couleurs, zone de défilement, caractères larges, curseur placé.
    const VIM: &str = "\x1b[?1049h\x1b[22;0;0t\x1b]0;vim notes.md\x07\x1b[?1h\x1b=\x1b[?2004h\
        \x1b[?1006h\x1b[?1002h\x1b[2 q\x1b[H\x1b[2J\x1b[1;1H\x1b[44;37m NORMAL  notes.md \x1b[K\x1b[0m\
        \x1b[3;3H\x1b[1;31mbold red\x1b[0m \x1b[7;3H日本 é\u{301}\x1b[2;20r\x1b)0\x0e\x1b[5;10H\
        \x1b[33;41mlqqk\x0f\x1b[0m\x1b[20;1H\n\n\nscrolled-in-region\x1b[12;8H";

    /// Réglage `scrollback` abaissé entre deux démarrages : le terminal restauré garde les 1000 lignes
    /// d'historique les plus récentes, sous la nouvelle limite.
    #[tokio::test]
    async fn restore_with_lower_scrollback_keeps_newest() {
        let mut home = Home::start().await;
        let conn = home.conn().await;
        let cwd = home.workdir("scrollback");
        let script = "i=1; while [ $i -le 5000 ]; do echo L$i; i=$((i+1)); done; exec sleep 600";
        let id = conn
            .terminal_create(create(&["sh", "-c", script], &cwd))
            .await
            .unwrap();
        until(&conn, &id, "L5000", |l| has(l, "L5000")).await;
        home.kill_daemon();
        std::fs::write(
            home.paths.settings_path(),
            r#"{"terminal":{"scrollback":1000}}"#,
        )
        .unwrap();
        home.launch_daemon().await;
        let conn = home.conn().await;
        until_alive(&conn, &id).await;
        let s = snapshot(&conn, &id).await;
        assert_eq!(s.scrollback_limit, Some(1000));
        let history = &s.primary.as_ref().unwrap().scrollback;
        assert_eq!(history.len(), 1000);
        let screen = lines(&s);
        let last = screen.iter().rposition(|l| l == "L5000").unwrap();
        // Historique puis écran : 1000 lignes consécutives jusqu'à L5000 (les plus anciennes perdues).
        let first = &screen[0];
        let n: usize = first.strip_prefix('L').unwrap().parse().unwrap();
        assert_eq!(n + last, 5000, "{first} … L5000 à la ligne {last}");
        assert!(n > 3900, "{first}");
    }

    /// `kill -9` du démon : le démon relancé restaure point de reprise et journal, puis lit les octets
    /// non accusés ; l'instantané servi est celui d'avant, cellule par cellule.
    #[tokio::test]
    async fn kill9_restores_exact_screen() {
        let mut home = Home::start().await;
        let conn = home.conn().await;
        let cwd = home.workdir("kill9");
        let prelude = cwd.join("prelude");
        let mut colored = String::new();
        for i in 0..40 {
            colored +=
                &format!("\x1b[38;5;{i}mcouleur {i}\x1b[0m \x1b[48;2;10;20;30mfond\x1b[0m\r\n");
        }
        std::fs::write(&prelude, colored).unwrap();
        let vim = cwd.join("vim");
        let mut corpus = VIM.to_string();
        for r in 8..12 {
            corpus += &format!("\x1b[{r};1H\x1b[34m~\x1b[0m ligne {r}");
        }
        corpus += "\x1b[15;1HFIN-DU-CORPUS\x1b[12;8H";
        std::fs::write(&vim, corpus).unwrap();
        // Plus de 5 Mio d'abord : un point de reprise, puis le journal derrière.
        let script = "yes 'remplissage du journal' | head -c 6000000; cat prelude; cat vim; \
                      exec sleep 600";
        // Taille de départ autre que 80×24 : le point de reprise la porte.
        let req = v1::TerminalCreate {
            cols: 100,
            rows: 30,
            ..create(&["sh", "-c", script], &cwd)
        };
        let id = conn.terminal_create(req).await.unwrap();
        let before = until(&conn, &id, "corpus", |l| has(l, "FIN-DU-CORPUS")).await;
        assert!(before.modes & ALT_SCREEN != 0);
        assert_eq!((before.cols, before.rows), (100, 30));
        let dir = home.terminal_dir(&id);
        let checkpoint = std::fs::read(dir.join("checkpoint.bin")).unwrap();
        let offset = u64::from_le_bytes(checkpoint[..8].try_into().unwrap());
        assert!(offset > 0, "point de reprise à {offset}");
        assert!(std::fs::metadata(dir.join("journal.bin")).unwrap().len() > 0);

        home.kill_daemon();
        home.launch_daemon().await;
        let conn = home.conn().await;
        until_alive(&conn, &id).await;
        let after = snapshot(&conn, &id).await;
        assert_eq!(after, before, "instantané après kill -9");
    }

    /// Une mise à jour synchronisée jamais fermée est vidée par l'horloge (1 s), pas par les octets : la
    /// transition est journalisée, la relecture la rejoue au même endroit, avant le redimensionnement et
    /// la suite. L'instantané après `kill -9` est celui d'avant, cellule par cellule.
    #[tokio::test]
    async fn flushed_sync_update_restores_exact_screen() {
        let mut home = Home::start().await;
        let conn = home.conn().await;
        let cwd = home.workdir("sync");
        let script = "stty -echo; printf '\\033[?2026hAVANT-SYNC'; read x; printf ' APRES-B'; \
                      exec sleep 600";
        let id = conn
            .terminal_create(create(&["sh", "-c", script], &cwd))
            .await
            .unwrap();
        until(&conn, &id, "vidage de la mise à jour", |l| {
            has(l, "AVANT-SYNC")
        })
        .await;
        conn.terminal_resize(&id, 60, 20).await.unwrap();
        conn.terminal_input(&id, b"\n").await.unwrap();
        let before = until(&conn, &id, "suite", |l| has(l, "AVANT-SYNC APRES-B")).await;
        assert_eq!((before.cols, before.rows), (60, 20));

        home.kill_daemon();
        home.launch_daemon().await;
        let conn = home.conn().await;
        until_alive(&conn, &id).await;
        let after = snapshot(&conn, &id).await;
        assert_eq!(after, before, "instantané après kill -9");
    }

    /// Point de reprise toutes les 5 Mio de journal : un seul point de reprise (remplacé), un journal
    /// qui repart de zéro ; plus de 10 Mio écrits donnent un point de reprise au-delà de 9 Mio.
    #[tokio::test]
    async fn checkpoint_every_5mib() {
        let home = Home::start().await;
        let conn = home.conn().await;
        let cwd = home.workdir("flot");
        let script = "yes 0123456789abcdef | head -c 11000000; echo; echo FIN; exec sleep 600";
        let id = conn
            .terminal_create(create(&["sh", "-c", script], &cwd))
            .await
            .unwrap();
        until(&conn, &id, "FIN", |l| has(l, "FIN")).await;
        let dir = home.terminal_dir(&id);
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["checkpoint.bin", "journal.bin"]);
        let checkpoint = std::fs::read(dir.join("checkpoint.bin")).unwrap();
        let offset = u64::from_le_bytes(checkpoint[..8].try_into().unwrap());
        // Un point de reprise couvre moins de 5 Mio d'octets du PTY (en-têtes de trames compris) : au-delà,
        // il y en a eu au moins deux.
        assert!(
            (5 << 20..12_000_000).contains(&offset),
            "point de reprise à {offset}"
        );
        let journal = std::fs::read(dir.join("journal.bin")).unwrap();
        assert!(journal.len() < (5 << 20) + (128 << 10), "{}", journal.len());
        // Le journal repart exactement du point de reprise.
        let (records, len) = frames(&journal);
        assert_eq!(len, journal.len());
        assert_eq!(records[0].0, offset);
        let end = records.last().map(|r| r.0 + r.1.len() as u64).unwrap();
        assert!(end >= 11_000_000, "{end}");
    }

    /// Code de sortie de `id`, attendu sur `events`.
    async fn exit_code(
        events: &mut tokio::sync::broadcast::Receiver<v1::Event>,
        id: &str,
    ) -> Option<i32> {
        timeout(WAIT, async {
            loop {
                if let Some(v1::event::Kind::TerminalExited(e)) = events.recv().await.unwrap().kind
                    && e.terminal_id == id
                {
                    return e.code;
                }
            }
        })
        .await
        .expect("TerminalExited attendu")
    }

    /// Relance d'un terminal sorti : même identifiant, flux attaché conservé, l'historique puis l'invite
    /// d'un shell neuf dans le même dossier ; plus sorti, ni en mémoire ni en base (un démon relancé le
    /// restaure).
    #[tokio::test]
    async fn relaunch_exited_terminal_keeps_history() {
        let mut home = Home::start().await;
        let conn = home.conn().await;
        let mut events = conn.events();
        let cwd = home.workdir("relance");
        let id = conn
            .terminal_create(create(&["sh", "-c", "echo avant; exit 3"], &cwd))
            .await
            .unwrap();
        assert_eq!(exit_code(&mut events, &id).await, Some(3));
        let mut stream = conn.terminal_attach(&id, 0, 0).await.unwrap();
        assert!(matches!(
            timeout(WAIT, stream.next()).await.unwrap(),
            Some(TerminalUpdate::Snapshot(_))
        ));
        conn.terminal_relaunch(&id).await.unwrap();
        // Le flux continue : une image du shell relancé.
        assert!(matches!(
            timeout(WAIT, stream.next()).await.unwrap(),
            Some(TerminalUpdate::Frame(_))
        ));
        until_alive(&conn, &id).await;
        ready(&conn, &id).await;
        let screen = lines(&snapshot(&conn, &id).await);
        let avant = screen.iter().position(|l| l == "avant").unwrap();
        let prompt = screen.iter().rposition(|l| !l.is_empty()).unwrap();
        assert!(avant < prompt, "{screen:#?}");
        conn.terminal_input(&id, &line("pwd")).await.unwrap();
        until(&conn, &id, "dossier du shell relancé", |l| {
            l.iter()
                .any(|l| l.ends_with("relance") && !l.contains("pwd"))
        })
        .await;
        let listed = conn.terminal_list().await.unwrap();
        let info = listed.iter().find(|t| t.terminal_id == id).unwrap();
        assert!(!info.exited && info.exit_code.is_none(), "{info:?}");

        home.kill_daemon();
        home.launch_daemon().await;
        let conn = home.conn().await;
        until_alive(&conn, &id).await;
        until(&conn, &id, "historique", |l| has(l, "avant")).await;
    }

    /// Effacer vide écran et historique, et le journal le rejoue : après `kill -9` du démon, toujours
    /// vide.
    #[tokio::test]
    async fn clear_survives_kill9() {
        let mut home = Home::start().await;
        let conn = home.conn().await;
        let cwd = home.workdir("effacer");
        let id = conn
            .terminal_create(create(&["sh", "-c", "seq 1 200; exec sleep 600"], &cwd))
            .await
            .unwrap();
        let full = until(&conn, &id, "200", |l| has(l, "200")).await;
        assert!(!full.primary.unwrap_or_default().scrollback.is_empty());
        conn.terminal_clear(&id).await.unwrap();
        let cleared = until(&conn, &id, "effacé", |l| l.iter().all(String::is_empty)).await;
        assert!(
            cleared
                .primary
                .clone()
                .unwrap_or_default()
                .scrollback
                .is_empty()
        );

        home.kill_daemon();
        home.launch_daemon().await;
        let conn = home.conn().await;
        until_alive(&conn, &id).await;
        let after = snapshot(&conn, &id).await;
        assert_eq!(after, cleared, "instantané après kill -9");
    }

    /// Réinitialiser quitte l'écran alternatif ; le journal le rejoue : identique après `kill -9`.
    #[tokio::test]
    async fn reset_leaves_alt_screen() {
        let mut home = Home::start().await;
        let conn = home.conn().await;
        let cwd = home.workdir("reinit");
        let script = "printf '\\033[?1049hPLEIN-ECRAN'; exec sleep 600";
        let id = conn
            .terminal_create(create(&["sh", "-c", script], &cwd))
            .await
            .unwrap();
        let alt = until(&conn, &id, "plein écran", |l| has(l, "PLEIN-ECRAN")).await;
        assert!(alt.modes & ALT_SCREEN != 0);
        conn.terminal_reset(&id).await.unwrap();
        let reset = until(&conn, &id, "réinitialisé", |l| !has(l, "PLEIN-ECRAN")).await;
        assert_eq!(reset.modes & ALT_SCREEN, 0);

        home.kill_daemon();
        home.launch_daemon().await;
        let conn = home.conn().await;
        until_alive(&conn, &id).await;
        let after = snapshot(&conn, &id).await;
        assert_eq!(after, reset, "instantané après kill -9");
    }

    /// Invite, commande `un`/`deux` finie avec le code 7, nouvelle invite ; puis le terminal vit.
    const MARKED: &str = r"printf '\033]133;A\007\033]133;B\007\033]133;C\007'; echo un; echo deux; printf '\033]133;D;7\007\033]133;A\007'; exec sleep 600";

    /// Terminal `MARKED`, attendu jusqu'à ce que sa sortie soit écrite en base (au plus 1 s après).
    async fn marked(home: &Home) -> String {
        let conn = home.conn().await;
        let cwd = home.workdir("reperes");
        let id = conn
            .terminal_create(create(&["sh", "-c", MARKED], &cwd))
            .await
            .unwrap();
        let deadline = Instant::now() + WAIT;
        loop {
            let rows = db::open(&home.paths.db_path).unwrap().terminals().unwrap();
            let row = rows.iter().find(|r| r.id == id).unwrap();
            if row.shell.last_output.is_some() {
                assert_eq!(row.shell.last_phase, Some(v1::CommandPhase::Prompt as i32));
                assert!(row.shell.shell_ready);
                break;
            }
            assert!(Instant::now() < deadline, "repères jamais écrits en base");
            sleep(Duration::from_millis(50)).await;
        }
        let last = conn.terminal_last_output(&id).await.unwrap();
        assert_eq!(last.text.as_deref(), Some("un\ndeux"), "{last:?}");
        assert_eq!(last.exit_code, Some(7));
        id
    }

    async fn shell_ready(conn: &Connection, id: &str) -> bool {
        let listed = conn.terminal_list().await.unwrap();
        listed
            .iter()
            .find(|t| t.terminal_id == id)
            .unwrap()
            .shell_ready
    }

    /// Sortie de la dernière commande, `shell_ready` et dernière phase relus après `kill -9` du démon
    /// (PTY vivant : aucun repère ne repasse).
    #[tokio::test]
    async fn marks_survive_kill9() {
        let mut home = Home::start().await;
        let id = marked(&home).await;
        let before = home.conn().await.terminal_last_output(&id).await.unwrap();
        home.kill_daemon();

        home.launch_daemon().await;
        let conn = home.conn().await;
        until_alive(&conn, &id).await;
        assert_eq!(conn.terminal_last_output(&id).await.unwrap(), before);
        assert!(shell_ready(&conn, &id).await);
    }

    /// Redémarrage de la machine : le shell relancé n'a pas encore d'invite (`shell_ready` faux, en
    /// mémoire et en base), la sortie de la dernière commande reste.
    #[tokio::test]
    async fn reboot_keeps_last_output_resets_ready() {
        let mut home = Home::start().await;
        let id = marked(&home).await;
        let before = home.conn().await.terminal_last_output(&id).await.unwrap();
        home.kill_all();

        home.launch_host().await;
        home.launch_daemon().await;
        let conn = home.conn().await;
        until_alive(&conn, &id).await;
        assert_eq!(conn.terminal_last_output(&id).await.unwrap(), before);
        assert!(!shell_ready(&conn, &id).await);
        let deadline = Instant::now() + WAIT;
        while db::open(&home.paths.db_path).unwrap().terminals().unwrap()[0]
            .shell
            .shell_ready
        {
            assert!(
                Instant::now() < deadline,
                "shell_ready toujours vrai en base"
            );
            sleep(Duration::from_millis(50)).await;
        }
    }
}

/// Plafond abaissé sous le nombre de terminaux entre deux démarrages : la restauration (et la relance
/// des shells après le redémarrage de la machine) n'est jamais refusée ; une création l'est.
#[tokio::test]
async fn restore_ignores_limit() {
    let mut home = Home::start().await;
    let conn = home.conn().await;
    let cwd = home.workdir("plafond");
    let mut ids = Vec::new();
    for _ in 0..3 {
        ids.push(conn.terminal_create(create(shell(), &cwd)).await.unwrap());
    }
    home.kill_all();
    std::fs::write(
        home.paths.settings_path(),
        r#"{"terminal":{"max_terminals":1}}"#,
    )
    .unwrap();

    home.launch_host().await;
    home.launch_daemon().await;
    let conn = home.conn().await;
    for id in &ids {
        until_alive(&conn, id).await;
    }
    assert_eq!(conn.terminal_list().await.unwrap().len(), 3);
    let err = conn
        .terminal_create(create(shell(), &cwd))
        .await
        .unwrap_err();
    assert!(err.to_string().contains("limit"), "{err}");
}

/// `terminal.shell` introuvable : le terminal part avec le shell par défaut (`$SHELL`, `/bin/sh` ici)
/// et l'avis en tête, qui survit au `kill -9` du démon (point de reprise) ; après un redémarrage de la
/// machine, le shell relancé, toujours introuvable, le redonne après le séparateur.
#[cfg(unix)]
#[tokio::test]
async fn missing_shell_notice_survives_restart() {
    const NOTICE: &str = "shell `nyris-shell-absent` introuvable, shell par défaut lancé";
    let mut home = Home::start().await;
    std::fs::write(
        home.paths.settings_path(),
        r#"{"terminal":{"shell":"nyris-shell-absent"}}"#,
    )
    .unwrap();
    let cwd = home.workdir("avis");
    let conn = home.conn().await;
    let id = conn.terminal_create(create(&[], &cwd)).await.unwrap();
    ready(&conn, &id).await;
    let screen = lines(&snapshot(&conn, &id).await);
    assert_eq!(
        screen.first().map(String::as_str),
        Some(NOTICE),
        "{screen:#?}"
    );

    drop(conn);
    home.kill_daemon();
    home.launch_daemon().await;
    let conn = home.conn().await;
    let screen = lines(&snapshot(&conn, &id).await);
    assert_eq!(
        screen.first().map(String::as_str),
        Some(NOTICE),
        "{screen:#?}"
    );

    drop(conn);
    home.kill_all();
    home.launch_host().await;
    home.launch_daemon().await;
    let conn = home.conn().await;
    until_alive(&conn, &id).await;
    ready(&conn, &id).await;
    let screen = lines(&snapshot(&conn, &id).await);
    let separator = screen
        .iter()
        .position(|l| l.starts_with(SEPARATOR))
        .unwrap_or_else(|| panic!("séparateur absent : {screen:#?}"));
    assert_eq!(
        screen.get(separator + 1).map(String::as_str),
        Some(NOTICE),
        "{screen:#?}"
    );
    conn.terminal_kill(&id).await.unwrap();
}

/// Redémarrage simulé sous Windows : le shell relancé part avec `PSEUDOCONSOLE_INHERIT_CURSOR`. ConPTY
/// reprend le curseur (sa requête `ESC[6n` reçoit la réponse de l'émulateur du démon) au lieu d'effacer
/// l'écran : l'historique et le séparateur restent sur les rangées visibles (un effacement les pousserait
/// dans l'historique), l'invite du shell relancé vient après. Puis un redimensionnement et une commande :
/// le pseudo-console répond toujours, l'historique est toujours là.
#[cfg(windows)]
#[tokio::test]
async fn reborn_keeps_screen_with_inherit_cursor() {
    let mut home = Home::start().await;
    let conn = home.conn().await;
    let cwd = home.workdir("curseur");
    let id = conn.terminal_create(create(shell(), &cwd)).await.unwrap();
    ready(&conn, &id).await;
    conn.terminal_input(&id, &line("echo historique"))
        .await
        .unwrap();
    until(&conn, &id, "historique", |l| has(l, "historique")).await;
    drop(conn);
    home.kill_all();

    home.launch_host().await;
    home.launch_daemon().await;
    let conn = home.conn().await;
    until_alive(&conn, &id).await;
    until(&conn, &id, "séparateur", |l| {
        l.iter().any(|l| l.starts_with(SEPARATOR))
    })
    .await;
    ready(&conn, &id).await;
    let s = snapshot(&conn, &id).await;
    let text = |r: &v1::Row| r.runs.iter().map(|r| r.text.as_str()).collect::<String>();
    let visible: Vec<String> = s
        .primary
        .unwrap_or_default()
        .rows
        .iter()
        .map(|r| text(r).trim_end().to_owned())
        .collect();
    let history = visible.iter().position(|l| l == "historique");
    let separator = visible.iter().position(|l| l.starts_with(SEPARATOR));
    let prompt = visible.iter().rposition(|l| l.ends_with('>'));
    assert!(
        matches!((history, separator, prompt), (Some(h), Some(sep), Some(p)) if h < sep && sep < p),
        "écran effacé ou dans le désordre : {visible:#?}"
    );

    conn.terminal_resize(&id, 100, 24).await.unwrap();
    conn.terminal_input(&id, &line("echo apres")).await.unwrap();
    let after = until(&conn, &id, "commande après la relance", |l| {
        has(l, "apres")
    })
    .await;
    // Historique compris : un ConPTY qui repeint son tampon vide au redimensionnement peut sortir ces
    // lignes de l'écran visible (vérification manuelle), jamais les perdre.
    let after = lines(&after);
    assert!(
        has(&after, "historique") && after.iter().any(|l| l.starts_with(SEPARATOR)),
        "historique perdu après le redimensionnement : {after:#?}"
    );
    conn.terminal_kill(&id).await.unwrap();
}
