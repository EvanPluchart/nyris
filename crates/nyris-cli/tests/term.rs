//! `nyris term` de bout en bout, et le test d'acceptation de J2a (spec §2, critères 3 à 5) : les terminaux
//! survivent à la fermeture de l'app, à la relance du démon, à son `kill -9` et au redémarrage de la machine.
//!
//! Le test lance lui-même pty-host et démon sous son dossier temporaire et ne tue que ces PID-là. La CLI
//! n'en lance jamais (binaire du démon introuvable pour elle) : aucun processus n'échappe au test.
//! Binaires `nyris-daemon` et `nyris-pty-host` à côté de `nyris` (`cargo test --workspace`).

use std::future::Future;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use assert_cmd::cargo::cargo_bin_cmd;
use nyris_protocol::v1::ClientKind;
use nyris_runtime::Paths;
use nyris_runtime::client::connect;
use nyris_runtime::endpoint::{Liveness, probe};
use nyris_runtime::{layout, tabs, token};

const WAIT: Duration = Duration::from_secs(20);
const SEPARATOR: &str = "── Session précédente — ";

fn bin(name: &str) -> PathBuf {
    let nyris = PathBuf::from(env!("CARGO_BIN_EXE_nyris"));
    nyris.with_file_name(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}

fn block_on<F: Future>(f: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(f)
}

/// Processus lancé par le test ; tué par son PID à la destruction.
struct Proc(Child);

impl Drop for Proc {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Proc {
    fn exited(&mut self) {
        let deadline = Instant::now() + WAIT;
        while self.0.try_wait().unwrap().is_none() {
            assert!(Instant::now() < deadline, "processus toujours vivant");
            sleep(Duration::from_millis(20));
        }
    }
}

/// Dossier temporaire, pty-host et démon lancés par le test, tués par leur PID à la destruction (démon
/// d'abord).
struct Home {
    daemon: Option<Proc>,
    host: Option<Proc>,
    paths: Paths,
    dir: tempfile::TempDir,
}

impl Home {
    fn start() -> Home {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(dir.path().join("home")).unwrap();
        let mut home = Home {
            daemon: None,
            host: None,
            paths,
            dir,
        };
        home.launch_host();
        home.launch_daemon();
        home
    }

    fn spawn(&self, name: &str) -> Proc {
        // Shells en `sh -l`, sans la configuration de l'utilisateur (son `HOME` est le dossier du test).
        let child = Command::new(bin(name))
            .env("NYRIS_HOME", &self.paths.data_dir)
            .env("NYRIS_PTY_HOST_IDLE_MS", "30000")
            .env("SHELL", "/bin/sh")
            .env("HOME", &self.paths.data_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        Proc(child)
    }

    /// Lance le pty-host et attend qu'il écoute, jeton publié : le démon s'y attache au lieu d'en
    /// lancer un.
    fn launch_host(&mut self) {
        let mut host = self.spawn("nyris-pty-host");
        let endpoint = self.paths.pty_host_endpoint().unwrap();
        let deadline = Instant::now() + WAIT;
        while !(token::read(&self.paths.pty_host_token_path()).is_ok()
            && block_on(probe(&endpoint)) == Liveness::Connected)
        {
            assert!(host.0.try_wait().unwrap().is_none(), "pty-host sorti");
            assert!(Instant::now() < deadline, "pty-host pas prêt");
            sleep(Duration::from_millis(50));
        }
        self.host = Some(host);
    }

    /// Lance le démon (le précédent doit être mort) et attend qu'il réponde.
    fn launch_daemon(&mut self) {
        self.daemon = Some(self.spawn("nyris-daemon"));
        let deadline = Instant::now() + WAIT;
        while block_on(connect(&self.paths, ClientKind::Cli)).is_err() {
            assert!(Instant::now() < deadline, "démon pas prêt");
            sleep(Duration::from_millis(50));
        }
    }

    /// `kill -9` du démon.
    fn kill_daemon(&mut self) {
        drop(self.daemon.take());
    }

    /// Redémarrage de la machine : démon et pty-host (et ses shells) tués.
    fn kill_all(&mut self) {
        self.kill_daemon();
        drop(self.host.take());
    }

    /// `nyris` visant ce dossier ; il ne peut pas lancer de démon.
    fn nyris(&self) -> assert_cmd::Command {
        let mut cmd = cargo_bin_cmd!("nyris");
        cmd.env("NYRIS_HOME", &self.paths.data_dir)
            .env("NYRIS_DAEMON_BIN", self.dir.path().join("absent"));
        cmd
    }

    /// `nyris term <args>` réussi ; sa sortie.
    fn term(&self, args: &[&str]) -> String {
        let out = self.nyris().arg("term").args(args).assert().success();
        String::from_utf8(out.get_output().stdout.clone()).unwrap()
    }

    /// `nyris term <args>` en échec ; son message d'erreur.
    fn term_fails(&self, args: &[&str]) -> String {
        let out = self.nyris().arg("term").args(args).assert().failure();
        String::from_utf8(out.get_output().stderr.clone()).unwrap()
    }

    /// `nyris term new <args>` : l'identifiant.
    fn new_terminal(&self, args: &[&str]) -> String {
        let id = self.term(&[&["new"], args].concat());
        id.trim().to_owned()
    }

    fn send(&self, id: &str, text: &str) {
        assert_eq!(self.term(&["send", id, text, "--enter"]), "");
    }

    fn send_raw(&self, id: &str, text: &str) {
        assert_eq!(self.term(&["send", id, text]), "");
    }

    /// Attend que `nyris term read --scrollback` (historique puis écran : la première peinture de ConPTY
    /// pousse l'écran dans l'historique) satisfasse `done` ; rend ses lignes.
    fn until(&self, id: &str, what: &str, done: impl Fn(&[String]) -> bool) -> Vec<String> {
        let deadline = Instant::now() + WAIT;
        loop {
            let out = self.term(&["read", id, "--scrollback"]);
            let lines: Vec<String> = out.lines().map(Into::into).collect();
            if done(&lines) {
                return lines;
            }
            assert!(
                Instant::now() < deadline,
                "{what} : pas vu en {WAIT:?}, écran :\n{lines:#?}"
            );
            sleep(Duration::from_millis(200));
        }
    }

    /// Attend l'invite du shell (dernière ligne finissant par `$`, `#`, `%` ou `>`) : une frappe envoyée
    /// avant partagerait la ligne de l'invite.
    fn ready(&self, id: &str) {
        let deadline = Instant::now() + WAIT;
        loop {
            let last = self.term(&["read", id, "--lines", "1"]);
            if last.trim_end().ends_with(['$', '#', '%', '>']) {
                return;
            }
            assert!(Instant::now() < deadline, "invite pas vue : {last:?}");
            sleep(Duration::from_millis(200));
        }
    }

    /// `echo <text>` dans `id`, et sa sortie attendue.
    fn echo(&self, id: &str, text: &str) {
        self.ready(id);
        self.send(id, &format!("echo {text}"));
        self.until(id, text, |l| has(l, text));
    }

    fn list(&self) -> Vec<serde_json::Value> {
        serde_json::from_str(&self.term(&["list", "--json"])).unwrap()
    }

    /// Attend que `id` soit listé vivant, avec un pid (PTY repris ou relancé) ; rend ce pid.
    fn until_alive(&self, id: &str) -> u64 {
        let deadline = Instant::now() + WAIT;
        loop {
            let list = self.list();
            let pid = list
                .iter()
                .find(|t| t["terminal_id"] == id && t["exited"] == false)
                .and_then(|t| t["pid"].as_u64())
                .filter(|&pid| pid != 0);
            if let Some(pid) = pid {
                return pid;
            }
            assert!(Instant::now() < deadline, "{id} pas vivant : {list:?}");
            sleep(Duration::from_millis(100));
        }
    }

    /// Reprise sans redémarrage (handover) : le même shell (même pid), sa sortie `out`, et aucun
    /// séparateur de session.
    fn handed_over(&self, id: &str, pid: u64, out: &str, what: &str) {
        assert_eq!(self.until_alive(id), pid, "{what} : shell remplacé");
        let lines = self.until(id, what, |l| has(l, out));
        let separator = lines.iter().any(|l| l.starts_with(SEPARATOR));
        assert!(!separator, "{what} : restauration à froid\n{lines:#?}");
    }

    /// Document enregistré de la disposition principale.
    fn layout(&self) -> String {
        block_on(async {
            let conn = connect(&self.paths, ClientKind::Cli).await.unwrap();
            conn.layout_get().await.unwrap().tree_json
        })
    }

    /// Un dossier de travail à nous, nommé `name`.
    fn workdir(&self, name: &str) -> String {
        let dir = self.dir.path().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        dir.to_string_lossy().into_owned()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        self.kill_all();
    }
}

fn has(lines: &[String], text: &str) -> bool {
    lines.iter().any(|l| l == text)
}

/// Document enregistré, lu comme l'app le lit.
fn doc(json: &str) -> tabs::Doc {
    tabs::parse_doc(json).unwrap().unwrap()
}

/// Arbre de l'onglet actif du document `json`.
fn active_tree(json: &str) -> serde_json::Value {
    let doc = doc(json);
    let tree = layout::to_json(&doc.active_tab().expect("un onglet actif").tree);
    serde_json::from_str(&tree).unwrap()
}

#[test]
fn cli_new_send_read() {
    let home = Home::start();
    let id = home.new_terminal(&[&home.workdir("projet")]);
    home.ready(&id);
    home.send(&id, "echo hi");
    home.until(&id, "hi", |l| has(l, "hi"));
    home.ready(&id);
    // `--lines` : les dernières lignes de l'écran, lignes vides du bas retirées (celles du milieu
    // gardées), ici la sortie et l'invite suivante.
    let last = home.term(&["read", &id, "--lines", "2"]);
    let last: Vec<&str> = last.lines().collect();
    assert_eq!(last.len(), 2, "{last:?}");
    assert_eq!(last[0], "hi");
    // Comme `tail -n` : les lignes vides du milieu restent.
    #[cfg(unix)]
    {
        home.send(&id, "printf 'avant\\n\\napres\\n'");
        home.until(&id, "printf", |l| has(l, "apres"));
        home.ready(&id);
        let last = home.term(&["read", &id, "--lines", "4"]);
        let last: Vec<&str> = last.lines().collect();
        assert_eq!(last[..3], ["avant", "", "apres"], "{last:?}");
        // Plus large que l'écran (80 colonnes) : une seule ligne logique.
        let long = "0".repeat(100);
        home.send(&id, "printf '%0100d\\n' 0");
        home.until(&id, "ligne repliée", |l| has(l, &long));
        home.ready(&id);
    }
    // Sans `--enter`, rien ne part : le texte attend sur la ligne de l'invite.
    home.send_raw(&id, "echo sans-entree");
    home.until(&id, "texte en attente", |l| {
        l.last().is_some_and(|l| l.ends_with("echo sans-entree"))
    });
}

#[test]
fn cli_list_json() {
    let home = Home::start();
    let cwd = home.workdir("liste");
    let shown = home.new_terminal(&[&cwd]);
    let out = home.term(&["new", &cwd, "--background", "--json"]);
    let created: serde_json::Value = serde_json::from_str(&out).unwrap();
    let hidden = created["terminal_id"].as_str().unwrap().to_owned();
    let list = home.list();
    assert_eq!(list.len(), 2, "{list:?}");
    for t in &list {
        let mut keys: Vec<_> = t.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "background",
                "cwd",
                "exit_code",
                "exited",
                "pid",
                "shell_ready",
                "terminal_id",
                "title",
                "workspace_id",
            ]
        );
        // Dossier inspecté (`sh` n'envoie pas d'OSC 7) : chemin réel, liens résolus.
        assert!(t["cwd"].as_str().unwrap().ends_with("liste"), "{t}");
        assert_eq!(t["exited"], false);
        assert_eq!(t["background"], t["terminal_id"] == hidden.as_str());
    }
    let ids: Vec<&str> = list
        .iter()
        .map(|t| t["terminal_id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&shown.as_str()) && ids.contains(&hidden.as_str()));
    // Texte : une ligne par terminal, identifiant en tête.
    let text = home.term(&["list"]);
    assert_eq!(text.lines().count(), 2, "{text}");
    assert!(text.lines().any(|l| l.starts_with(&shown)), "{text}");
}

/// `kill` d'un terminal vivant : il sort, puis il est oublié de lui-même (liste et dossier). Un
/// terminal sorti de lui-même reste listé : la frappe est refusée, l'écran reste lisible, et `kill`
/// l'oublie.
#[test]
fn cli_kill() {
    let home = Home::start();
    let id = home.new_terminal(&[&home.workdir("tue"), "--background"]);
    home.ready(&id);
    let dir = home.paths.terminals_dir().join(&id);
    assert!(dir.is_dir());
    assert_eq!(home.term(&["kill", &id]), "");
    let deadline = Instant::now() + WAIT;
    while !home.list().is_empty() || dir.exists() {
        assert!(Instant::now() < deadline, "terminal tué toujours là");
        sleep(Duration::from_millis(100));
    }
    for args in [["read", &id], ["kill", &id]] {
        let err = home.term_fails(&args);
        assert!(err.contains("inconnu"), "{err}");
    }

    let id = home.new_terminal(&[&home.workdir("sorti"), "--background"]);
    home.ready(&id);
    home.send(&id, "exit 3");
    let deadline = Instant::now() + WAIT;
    while home.list()[0]["exited"] != true {
        assert!(Instant::now() < deadline, "terminal toujours vivant");
        sleep(Duration::from_millis(100));
    }
    // Sorti de lui-même : toujours listé un moment après.
    sleep(Duration::from_millis(500));
    assert_eq!(home.list().len(), 1);
    let err = home.term_fails(&["send", &id, "echo perdu", "--enter"]);
    assert!(err.contains("sorti"), "{err}");
    home.term(&["read", &id]);
    home.term(&["kill", &id]);
    assert_eq!(home.list(), Vec::<serde_json::Value>::new());
}

/// `--split right` : à droite du panneau actif de l'onglet actif, sans nouvel onglet.
#[test]
fn new_adds_pane_to_layout() {
    let home = Home::start();
    let cwd = home.workdir("panneaux");
    let a = home.new_terminal(&[&cwd]);
    // Disposition vide : le premier terminal ouvre le premier onglet, de lui seul.
    let json = home.layout();
    assert_eq!(layout::doc_version(&json), 2);
    assert_eq!(
        active_tree(&json),
        serde_json::json!({"terminal": a, "active": true})
    );
    let b = home.new_terminal(&[&cwd, "--split", "right"]);
    let c = home.new_terminal(&[&cwd, "--split", "right"]);
    // Hors disposition.
    home.new_terminal(&[&cwd, "--background"]);
    let json = home.layout();
    assert_eq!(doc(&json).tabs.len(), 1);
    assert_eq!(
        active_tree(&json),
        serde_json::json!({"split": "h", "children": [
            {"terminal": a},
            {"terminal": b},
            {"terminal": c, "active": true},
        ]})
    );
}

/// Sans option : un nouvel onglet, actif, qui porte le titre demandé.
#[test]
fn term_new_adds_tab() {
    let home = Home::start();
    let cwd = home.workdir("onglets");
    let a = home.new_terminal(&[&cwd]);
    let b = home.new_terminal(&[&cwd, "--title", "Dev"]);
    let doc = doc(&home.layout());
    assert_eq!(doc.tabs.len(), 2, "{doc:?}");
    assert_eq!(doc.tabs[0].tree.panes(), [a.as_str()]);
    assert_eq!(doc.tabs[0].label, None);
    assert_eq!(doc.tabs[1].tree.panes(), [b.as_str()]);
    assert_eq!(doc.tabs[1].label.as_deref(), Some("Dev"));
    assert_eq!(doc.active.as_deref(), Some(doc.tabs[1].id.as_str()));
}

/// `--split down` : sous le panneau actif de l'onglet actif ; les autres onglets ne bougent pas.
#[test]
fn term_new_split_down() {
    let home = Home::start();
    let cwd = home.workdir("dessous");
    let a = home.new_terminal(&[&cwd]);
    let b = home.new_terminal(&[&cwd]);
    let c = home.new_terminal(&[&cwd, "--split", "down"]);
    let json = home.layout();
    assert_eq!(doc(&json).tabs.len(), 2);
    assert_eq!(
        active_tree(&json),
        serde_json::json!({"split": "v", "children": [
            {"terminal": b},
            {"terminal": c, "active": true},
        ]})
    );
    assert_eq!(doc(&json).tabs[0].tree.panes(), [a.as_str()]);
}

/// Un document plus récent que ce client est refusé avant toute création : aucun terminal orphelin.
#[test]
fn term_new_refuses_newer_document_before_creating() {
    let home = Home::start();
    let newer = r#"{"v":3,"tabs":[]}"#;
    block_on(async {
        let conn = connect(&home.paths, ClientKind::Cli).await.unwrap();
        conn.layout_set(newer, None).await.unwrap();
    });
    let err = home.term_fails(&["new", &home.workdir("refus")]);
    assert!(err.contains("plus récente"), "{err}");
    assert_eq!(home.list(), Vec::<serde_json::Value>::new());
    assert_eq!(home.layout(), newer);
}

/// Acceptation J2a : deux terminaux avec leur sortie survivent à la fermeture de l'app, à la relance du
/// démon, à son `kill -9`, puis au redémarrage de la machine (historique, séparateur, shell neuf dans le
/// même dossier).
#[test]
fn terminals_survive_everything() {
    let mut home = Home::start();
    let a = home.new_terminal(&[&home.workdir("projet-a")]);
    let b = home.new_terminal(&[&home.workdir("projet-b"), "--background"]);
    home.echo(&a, "sortie-a");
    home.echo(&b, "sortie-b");
    let (pid_a, pid_b) = (home.until_alive(&a), home.until_alive(&b));

    // L'app s'attache, tape (elle devient pilote), puis se ferme.
    home.ready(&a);
    block_on(async {
        let app = connect(&home.paths, ClientKind::Desktop).await.unwrap();
        let _view = app.terminal_attach(&a, 80, 24).await.unwrap();
        app.terminal_input(&a, b"echo app-ouverte\r").await.unwrap();
    });
    home.handed_over(&a, pid_a, "app-ouverte", "app fermée");
    home.handed_over(&b, pid_b, "sortie-b", "app fermée");

    // Mise à jour : le démon s'arrête, un autre reprend les mêmes shells.
    home.nyris().args(["daemon", "stop"]).assert().success();
    home.daemon.as_mut().unwrap().exited();
    home.launch_daemon();
    home.handed_over(&a, pid_a, "app-ouverte", "démon relancé");
    home.handed_over(&b, pid_b, "sortie-b", "démon relancé");
    home.echo(&a, "apres-relance");

    // Démon tué : le suivant restaure l'écran et reprend les shells.
    home.kill_daemon();
    home.launch_daemon();
    home.handed_over(&a, pid_a, "apres-relance", "démon tué");
    home.handed_over(&b, pid_b, "sortie-b", "démon tué");
    home.echo(&b, "apres-kill9");

    // Redémarrage : plus aucun PTY. Historique, séparateur, puis un shell neuf dans le même dossier.
    home.kill_all();
    home.launch_host();
    home.launch_daemon();
    let pwd = if cfg!(windows) {
        "(Get-Location).Path"
    } else {
        "pwd"
    };
    for (id, pid, out, dir) in [
        (&a, pid_a, "apres-relance", "projet-a"),
        (&b, pid_b, "apres-kill9", "projet-b"),
    ] {
        assert_ne!(home.until_alive(id), pid, "shell neuf attendu");
        let screen = home.until(id, "séparateur", |l| {
            l.iter().any(|l| l.starts_with(SEPARATOR))
        });
        let history = screen.iter().position(|l| l == out);
        let separator = screen.iter().position(|l| l.starts_with(SEPARATOR));
        assert!(history.is_some() && history < separator, "{screen:#?}");
        home.ready(id);
        home.send(id, pwd);
        home.until(id, "dossier du shell neuf", |l| {
            l.iter().any(|l| l.ends_with(dir) && !l.contains(pwd))
        });
    }
    assert_eq!(home.list().len(), 2);
}
