//! Terminaux du démon de bout en bout : vrai pty-host lancé par le test (tué par son PID), vrai démon
//! (arrêté à la fin), vrais shells. Les clients tiennent un écran à partir de l'instantané et des
//! images, comme le ferait l'application.

mod common;

use std::time::{Duration, Instant};

use nyris_protocol::v1::{self, ClientKind};
use nyris_runtime::Paths;
use nyris_runtime::client::{
    ClientError, Connection, TerminalStream, TerminalUpdate, ensure_daemon_with,
};
use tokio::sync::broadcast;
use tokio::time::timeout;

const WAIT: Duration = Duration::from_secs(15);
/// `TermMode::ALT_SCREEN` d'alacritty.
const ALT_SCREEN: u32 = 1 << 12;
#[cfg(windows)]
const ENTER: &str = "\r\n";
#[cfg(unix)]
const ENTER: &str = "\n";

/// Dossier temporaire, pty-host lancé par le test et démon ; démon arrêté, puis pty-host tué par son
/// PID (ses shells reçoivent SIGHUP), à la destruction.
struct Home {
    paths: Paths,
    _host: common::Proc,
    _dir: tempfile::TempDir,
}

impl Home {
    async fn new() -> Home {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::from_home(dir.path().to_path_buf()).unwrap();
        let host = common::launch_host(&paths).await;
        Home {
            paths,
            _host: host,
            _dir: dir,
        }
    }

    async fn client(&self, kind: ClientKind) -> Connection {
        ensure_daemon_with(&self.paths, kind, common::daemon_bin())
            .await
            .unwrap()
    }

    async fn desktop(&self) -> Connection {
        self.client(ClientKind::Desktop).await
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        common::stop_daemons(&self.paths);
    }
}

fn create(argv: &[&str], cols: u32, rows: u32) -> v1::TerminalCreate {
    v1::TerminalCreate {
        argv: argv.iter().map(|&a| a.into()).collect(),
        cols,
        rows,
        ..Default::default()
    }
}

/// Shell interactif.
fn shell() -> v1::TerminalCreate {
    if cfg!(windows) {
        create(&["cmd", "/d"], 80, 24)
    } else {
        create(&["sh"], 80, 24)
    }
}

fn line(text: &str) -> Vec<u8> {
    format!("{text}{ENTER}").into_bytes()
}

fn row_text(row: &v1::Row) -> String {
    row.runs.iter().map(|r| r.text.as_str()).collect()
}

/// Écran d'un client, tenu à partir de l'instantané et des images (règles de `Frame`).
#[derive(Debug, Default, Clone, PartialEq)]
struct Screen {
    cols: u32,
    rows: Vec<String>,
    cursor: (u32, u32),
    modes: u32,
    title: Option<String>,
}

impl Screen {
    fn apply(&mut self, update: TerminalUpdate) {
        match update {
            TerminalUpdate::Snapshot(s) => {
                let s = *s;
                let grid = if s.modes & ALT_SCREEN != 0 {
                    s.alt
                } else {
                    s.primary
                };
                let grid = grid.unwrap_or_default();
                self.cols = s.cols;
                self.rows = vec![String::new(); s.rows as usize];
                for (i, row) in grid.rows.iter().enumerate() {
                    self.rows[i] = row_text(row);
                }
                let c = grid.cursor.unwrap_or_default();
                self.cursor = (c.line, c.col);
                self.modes = s.modes;
                self.title = s.title;
            }
            TerminalUpdate::Frame(f) => {
                self.cols = f.cols;
                self.rows.resize(f.lines as usize, String::new());
                if !f.history_reset {
                    let n = (f.scrolled_into_history as usize).min(self.rows.len());
                    self.rows.drain(..n);
                    self.rows.resize(f.lines as usize, String::new());
                }
                for r in &f.rows {
                    self.rows[r.index as usize] = r.row.as_ref().map(row_text).unwrap_or_default();
                }
                let c = f.cursor.unwrap_or_default();
                self.cursor = (c.line, c.col);
                self.modes = f.modes;
                if let Some(title) = f.title {
                    self.title = (!title.is_empty()).then_some(title);
                }
            }
        }
    }

    /// Une ligne de l'écran vaut exactement `text` (espaces de fin ignorés).
    fn has_line(&self, text: &str) -> bool {
        self.rows.iter().any(|r| r.trim_end() == text)
    }

    /// Une ligne de l'écran contient `text` (l'invite peut la précéder).
    #[cfg(unix)]
    fn contains(&self, text: &str) -> bool {
        self.rows.iter().any(|r| r.contains(text))
    }
}

/// Client attaché : son flux et son écran.
struct View {
    stream: TerminalStream,
    screen: Screen,
    /// `lines_pushed` et `epoch` de la dernière image appliquée par `until` ou `settle`.
    pushed: (u64, u64),
}

impl View {
    async fn attach(conn: &Connection, id: &str, cols: u16, rows: u16) -> View {
        let mut stream = conn.terminal_attach(id, cols, rows).await.unwrap();
        let mut screen = Screen::default();
        match timeout(WAIT, stream.next()).await.unwrap() {
            Some(u @ TerminalUpdate::Snapshot(_)) => screen.apply(u),
            other => panic!("instantané attendu en premier : {other:?}"),
        }
        View {
            stream,
            screen,
            pushed: (0, 0),
        }
    }

    /// Applique les images jusqu'à ce que `done` soit vrai.
    async fn until(&mut self, what: &str, done: impl Fn(&Screen) -> bool) {
        let deadline = Instant::now() + WAIT;
        while !done(&self.screen) {
            let left = deadline.saturating_duration_since(Instant::now());
            match timeout(left, self.stream.next()).await {
                Ok(Some(TerminalUpdate::Frame(f))) => {
                    self.pushed = (f.lines_pushed, f.epoch);
                    self.screen.apply(TerminalUpdate::Frame(f));
                }
                Ok(other) => panic!("image attendue ({what}) : {other:?}"),
                Err(_) => panic!("{what} : pas vu en {WAIT:?}, écran :\n{:#?}", self.screen),
            }
        }
    }

    async fn until_line(&mut self, text: &str) {
        self.until(text, |s| s.has_line(text)).await;
    }

    /// Le flux finit (`None`) avant `WAIT`, images éventuelles comprises.
    async fn ended(&mut self) {
        timeout(WAIT, async {
            while let Some(update) = self.stream.next().await {
                self.screen.apply(update);
            }
        })
        .await
        .expect("flux toujours ouvert");
    }

    /// Applique les images reçues pendant `quiet` sans nouvelle.
    #[cfg(unix)]
    async fn settle(&mut self, quiet: Duration) {
        while let Ok(update) = timeout(quiet, self.stream.next()).await {
            let update = update.expect("flux fermé");
            if let TerminalUpdate::Frame(f) = &update {
                self.pushed = (f.lines_pushed, f.epoch);
            }
            self.screen.apply(update);
        }
    }
}

/// Attend l'invite du shell `id` (dernière ligne non vide finissant par `$`, `#`, `%` ou `>`) : une
/// frappe envoyée avant serait renvoyée en écho avant elle, et sa sortie partagerait la ligne de
/// l'invite (`$ hello`). Attachement sans taille : ne compte pas comme une vue.
async fn ready(conn: &Connection, id: &str) {
    let mut view = View::attach(conn, id, 0, 0).await;
    view.until("invite", |s| {
        s.rows
            .iter()
            .map(|r| r.trim_end())
            .rfind(|r| !r.is_empty())
            .is_some_and(|r| r.ends_with(['$', '#', '%', '>']))
    })
    .await;
}

async fn wait_exit(events: &mut broadcast::Receiver<v1::Event>, id: &str) -> Option<i32> {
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

#[tokio::test]
async fn create_attach_echo() {
    let home = Home::new().await;
    let conn = home.desktop().await;
    let id = conn.terminal_create(shell()).await.unwrap();
    ready(&conn, &id).await;
    let mut view = View::attach(&conn, &id, 80, 24).await;
    conn.terminal_input(&id, &line("echo hello")).await.unwrap();
    view.until_line("hello").await;
    let listed = conn.terminal_list().await.unwrap();
    let info = listed.iter().find(|t| t.terminal_id == id).unwrap();
    assert!(!info.exited && info.pid != 0, "{info:?}");
    conn.terminal_kill(&id).await.unwrap();
}

#[tokio::test]
async fn exit_event_and_code() {
    let home = Home::new().await;
    let conn = home.desktop().await;
    let mut events = conn.events();
    let argv: &[&str] = if cfg!(windows) {
        &["cmd", "/d", "/c", "exit 3"]
    } else {
        &["sh", "-c", "exit 3"]
    };
    let id = conn.terminal_create(create(argv, 80, 24)).await.unwrap();
    assert_eq!(wait_exit(&mut events, &id).await, Some(3));
    let listed = conn.terminal_list().await.unwrap();
    let info = listed.iter().find(|t| t.terminal_id == id).unwrap();
    assert!(info.exited, "{info:?}");
    assert_eq!(info.exit_code, Some(3));
    // Déjà sorti : `kill` l'oublie.
    conn.terminal_kill(&id).await.unwrap();
    let listed = conn.terminal_list().await.unwrap();
    assert!(listed.iter().all(|t| t.terminal_id != id), "{listed:?}");
}

#[tokio::test]
async fn input_to_unknown_terminal_is_not_found() {
    let home = Home::new().await;
    let conn = home.desktop().await;
    let err = conn.terminal_input("inconnu", b"x").await.unwrap_err();
    assert!(err.to_string().contains("not_found"), "{err}");
}

/// Un terminal sorti reste visible (dernier écran) ; l'oublier finit les flux attachés.
#[tokio::test]
async fn attach_to_exited_then_forget_ends_stream() {
    let home = Home::new().await;
    let conn = home.desktop().await;
    let mut events = conn.events();
    let argv: &[&str] = if cfg!(windows) {
        &["cmd", "/d", "/c", "echo dernier& exit 3"]
    } else {
        &["sh", "-c", "echo dernier; exit 3"]
    };
    let id = conn.terminal_create(create(argv, 80, 24)).await.unwrap();
    assert_eq!(wait_exit(&mut events, &id).await, Some(3));
    let mut view = View::attach(&conn, &id, 80, 24).await;
    // Dernière sortie de ConPTY à la fin du processus : pas vérifiée ici sous Windows.
    if cfg!(unix) {
        assert!(view.screen.has_line("dernier"), "{:#?}", view.screen);
    }
    conn.terminal_kill(&id).await.unwrap();
    view.ended().await;
}

/// Relancer un terminal vivant est refusé (`not_exited`), un inconnu aussi (`not_found`).
#[tokio::test]
async fn relaunch_live_terminal_refused() {
    let home = Home::new().await;
    let conn = home.desktop().await;
    let id = conn.terminal_create(shell()).await.unwrap();
    let err = conn.terminal_relaunch(&id).await.unwrap_err();
    assert!(err.to_string().contains("not_exited"), "{err}");
    let err = conn.terminal_relaunch("inconnu").await.unwrap_err();
    assert!(err.to_string().contains("not_found"), "{err}");
    let listed = conn.terminal_list().await.unwrap();
    let info = listed.iter().find(|t| t.terminal_id == id).unwrap();
    assert!(!info.exited, "{info:?}");
    conn.terminal_kill(&id).await.unwrap();
}

/// `LayoutSet` réussi : toutes les connexions reçoivent `LayoutChanged` avec l'arbre enregistré.
#[tokio::test]
async fn layout_set_broadcasts_layout_changed() {
    let home = Home::new().await;
    let a = home.desktop().await;
    let b = home.desktop().await;
    let mut events = b.events();
    let tree = r#"{"split":"v","children":[{"leaf":"x"},{"leaf":"y"}]}"#;
    let version = a.layout_set(tree, None).await.unwrap();
    assert_eq!(version, 1);
    let got = timeout(WAIT, async {
        loop {
            if let Some(v1::event::Kind::LayoutChanged(l)) = events.recv().await.unwrap().kind {
                return l;
            }
        }
    })
    .await
    .expect("LayoutChanged attendu");
    assert_eq!((got.tree_json.as_str(), got.version), (tree, version));
}

/// Écriture fondée sur une version périmée : erreur `conflict`, arbre et version inchangés, aucun
/// `LayoutChanged`. La bonne version écrit et rend la suivante.
#[tokio::test]
async fn layout_conflict_error_code() {
    let home = Home::new().await;
    let (a, b) = (home.desktop().await, home.desktop().await);
    let mut events = a.events();
    let seen = a.layout_get().await.unwrap();
    assert_eq!((seen.tree_json.as_str(), seen.version), ("", 0));
    // Un autre client écrit entre la lecture et l'écriture de `a`.
    assert_eq!(b.layout_set("b", Some(seen.version)).await.unwrap(), 1);
    let err = a.layout_set("a", Some(seen.version)).await.unwrap_err();
    match &err {
        ClientError::Daemon(e) => {
            assert_eq!(e.code, "conflict");
            assert_eq!(e.message, "disposition modifiée entre-temps");
        }
        other => panic!("conflict attendu : {other}"),
    }
    let now = a.layout_get().await.unwrap();
    assert_eq!((now.tree_json.as_str(), now.version), ("b", 1));
    assert_eq!(a.layout_set("a", Some(now.version)).await.unwrap(), 2);
    // Écriture refusée : aucun `LayoutChanged` entre celui de `b` et celui de la bonne écriture.
    let changes = timeout(WAIT, async {
        let mut changes = Vec::new();
        while changes.len() < 2 {
            if let Some(v1::event::Kind::LayoutChanged(l)) = events.recv().await.unwrap().kind {
                changes.push((l.tree_json, l.version));
            }
        }
        changes
    })
    .await
    .expect("LayoutChanged attendus");
    assert_eq!(changes, [("b".to_owned(), 1), ("a".to_owned(), 2)]);
}

/// `only_if_exited` sur un shell vivant (relancé par un autre client) : `not_exited`, rien de tué ni
/// marqué : sa sortie ensuite ne l'oublie pas. Une fois sorti, il est oublié.
#[tokio::test]
async fn kill_only_if_exited_spares_live_terminal() {
    let home = Home::new().await;
    let conn = home.desktop().await;
    let mut events = conn.events();
    let id = conn.terminal_create(shell()).await.unwrap();
    ready(&conn, &id).await;
    let err = conn.terminal_kill_exited(&id).await.unwrap_err();
    assert!(
        matches!(&err, ClientError::Daemon(e) if e.code == "not_exited"),
        "{err}"
    );
    conn.terminal_input(&id, &line("exit 0")).await.unwrap();
    assert_eq!(wait_exit(&mut events, &id).await, Some(0));
    let listed = conn.terminal_list().await.unwrap();
    let info = listed.iter().find(|t| t.terminal_id == id);
    assert!(
        info.is_some_and(|t| t.exited),
        "sorti, pas oublié : {listed:?}"
    );
    conn.terminal_kill_exited(&id).await.unwrap();
    let listed = conn.terminal_list().await.unwrap();
    assert!(listed.iter().all(|t| t.terminal_id != id), "{listed:?}");
}

/// `LayoutSet` concurrents : les `LayoutChanged` partent dans l'ordre des écritures, le dernier reçu est
/// l'arbre enregistré.
#[tokio::test]
async fn concurrent_layout_sets_broadcast_in_write_order() {
    // Tous les événements tiennent dans la file d'une connexion (64) : lus après coup.
    const SETS: usize = 25;
    let home = Home::new().await;
    let (a, b, watcher) = (
        home.desktop().await,
        home.desktop().await,
        home.desktop().await,
    );
    let mut events = watcher.events();
    let sets = |conn: Connection, name: &'static str| async move {
        for i in 0..SETS {
            conn.layout_set(&format!(r#"{{"leaf":"{name}{i}"}}"#), None)
                .await
                .unwrap();
        }
    };
    tokio::join!(sets(a, "a"), sets(b, "b"));
    let mut last = String::new();
    timeout(WAIT, async {
        for _ in 0..2 * SETS {
            loop {
                if let Some(v1::event::Kind::LayoutChanged(l)) = events.recv().await.unwrap().kind {
                    last = l.tree_json;
                    break;
                }
            }
        }
    })
    .await
    .expect("LayoutChanged attendus");
    assert_eq!(last, watcher.layout_get().await.unwrap().tree_json);
}

/// `main` et `floating` : chacune son arbre et sa version ; un conflit sur l'une laisse l'autre.
#[tokio::test]
async fn layouts_are_independent() {
    let home = Home::new().await;
    let conn = home.desktop().await;
    assert!(conn.supports(nyris_protocol::CAP_LAYOUT_NAMED));
    assert_eq!(conn.layout_set_in("main", "m1", Some(0)).await.unwrap(), 1);
    assert_eq!(conn.layout_set_in("main", "m2", Some(1)).await.unwrap(), 2);
    assert_eq!(
        conn.layout_set_in("floating", "f1", Some(0)).await.unwrap(),
        1
    );
    match conn.layout_set_in("floating", "f2", Some(2)).await {
        Err(ClientError::Daemon(e)) => assert_eq!(e.code, "conflict"),
        other => panic!("conflict attendu : {other:?}"),
    }
    let main = conn.layout_get_in("main").await.unwrap();
    assert_eq!((main.tree_json.as_str(), main.version), ("m2", 2));
    let floating = conn.layout_get_in("floating").await.unwrap();
    assert_eq!((floating.tree_json.as_str(), floating.version), ("f1", 1));
    assert_eq!(floating.name, "floating");
    // `layout.named.v1` ne connaît que ces deux noms : une faute de frappe échoue au lieu de créer
    // une disposition.
    match conn.layout_set_in("Floating", "x", None).await {
        Err(ClientError::Daemon(e)) => assert_eq!(e.code, "invalid_name"),
        other => panic!("invalid_name attendu : {other:?}"),
    }
}

/// Requête sans nom (ancien client) : la principale, en lecture comme en écriture.
#[tokio::test]
async fn old_client_reads_main_layout() {
    let home = Home::new().await;
    let conn = home.desktop().await;
    conn.layout_set_in("main", "m", None).await.unwrap();
    conn.layout_set_in("floating", "f", None).await.unwrap();
    let old = |method| conn.request(method);
    let v1::response::Result::Layout(got) = old(v1::request::Method::LayoutGet(v1::LayoutGet {
        name: String::new(),
    }))
    .await
    .unwrap() else {
        panic!("Layout attendu");
    };
    assert_eq!((got.tree_json.as_str(), got.version), ("m", 1));
    let set = v1::LayoutSet {
        tree_json: "m2".into(),
        expected_version: Some(1),
        name: String::new(),
    };
    old(v1::request::Method::LayoutSet(set)).await.unwrap();
    assert_eq!(conn.layout_get_in("main").await.unwrap().tree_json, "m2");
    assert_eq!(conn.layout_get_in("floating").await.unwrap().tree_json, "f");
}

/// Client qui n'annonce pas `layout.named.v1` : il ne reçoit que les `LayoutChanged` de `main`. Le
/// flottant écrit avant la principale : le premier reçu est celui de la principale.
#[tokio::test]
async fn old_client_never_sees_floating_changes() {
    use nyris_protocol::v1::{Envelope, envelope::Kind, hello::Auth};
    let home = Home::new().await;
    let conn = home.desktop().await;
    let mut old = nyris_runtime::client::open(&home.paths.endpoint().unwrap())
        .await
        .unwrap();
    let token = nyris_runtime::token::read(&home.paths.token_path()).unwrap();
    let hello = Kind::Hello(v1::Hello {
        protocol_version: nyris_protocol::PROTOCOL_VERSION,
        client_kind: ClientKind::Desktop as i32,
        client_version: "j2c1".into(),
        capabilities: vec![],
        auth: Some(Auth::LocalToken(token.to_vec())),
    });
    nyris_protocol::write_frame(&mut old, &Envelope { kind: Some(hello) })
        .await
        .unwrap();
    let mut recv = async || {
        timeout(WAIT, nyris_protocol::read_frame::<_, Envelope>(&mut old))
            .await
            .expect("trame attendue")
            .unwrap()
            .expect("connexion fermée")
            .kind
    };
    assert!(matches!(recv().await, Some(Kind::HelloAck(_))));
    conn.layout_set_in("floating", "f", None).await.unwrap();
    conn.layout_set_in("main", "m", None).await.unwrap();
    let changed = loop {
        if let Some(Kind::Event(v1::Event {
            kind: Some(v1::event::Kind::LayoutChanged(l)),
        })) = recv().await
        {
            break l;
        }
    };
    assert_eq!(
        (changed.tree_json.as_str(), changed.name.as_str()),
        ("m", "main")
    );
}

#[cfg(unix)]
mod unix {
    use super::*;
    use nyris_runtime::client::ClientError;

    /// Deux connexions sur le même terminal voient la même grille, et la même qu'un nouvel
    /// instantané.
    #[tokio::test]
    async fn two_clients_same_grid() {
        let home = Home::new().await;
        let a = home.desktop().await;
        let b = home.desktop().await;
        let id = a.terminal_create(shell()).await.unwrap();
        ready(&a, &id).await;
        let mut va = View::attach(&a, &id, 80, 24).await;
        let mut vb = View::attach(&b, &id, 80, 24).await;
        a.terminal_input(
            &id,
            &line("seq 1 60; printf '\\033[1;31mrouge\\033[0m\\n'; echo fin-$((1+1))"),
        )
        .await
        .unwrap();
        va.until_line("fin-2").await;
        vb.until_line("fin-2").await;
        va.settle(Duration::from_millis(300)).await;
        vb.settle(Duration::from_millis(300)).await;
        assert_eq!(va.screen, vb.screen);
        assert!(va.screen.has_line("60") && va.screen.has_line("rouge"));
        let fresh = View::attach(&b, &id, 80, 24).await;
        assert_eq!(fresh.screen, va.screen);

        // Écran alternatif et zone de défilement (DECSTBM) : seules les lignes 3 à 8 défilent.
        a.terminal_input(
            &id,
            &line(
                "printf '\\033[?1049h\\033[H\\033[2Jhaut\\033[3;8r\\033[3;1H'; seq 1 20; \
                 printf '\\033[r\\033[20;1H'; echo alt-$((1+1))",
            ),
        )
        .await
        .unwrap();
        va.until_line("alt-2").await;
        vb.until_line("alt-2").await;
        va.settle(Duration::from_millis(300)).await;
        vb.settle(Duration::from_millis(300)).await;
        assert_eq!(va.screen, vb.screen);
        assert!(va.screen.modes & ALT_SCREEN != 0);
        // La zone (6 lignes) garde 16 à 20 puis la ligne vide du dernier saut ; « haut » reste.
        assert_eq!(va.screen.rows[0].trim_end(), "haut");
        let zone: Vec<&str> = va.screen.rows[2..8].iter().map(|r| r.trim_end()).collect();
        assert_eq!(zone, ["16", "17", "18", "19", "20", ""]);
        assert_eq!(va.screen.rows[19].trim_end(), "alt-2");
        let fresh = View::attach(&b, &id, 80, 24).await;
        assert_eq!(fresh.screen, va.screen);

        a.terminal_input(&id, &line("printf '\\033[?1049l'; echo out-$((1+1))"))
            .await
            .unwrap();
        va.until_line("out-2").await;
        vb.until_line("out-2").await;
        va.settle(Duration::from_millis(300)).await;
        vb.settle(Duration::from_millis(300)).await;
        assert_eq!(va.screen, vb.screen);
        assert!(va.screen.modes & ALT_SCREEN == 0 && va.screen.has_line("60"));
        let fresh = View::attach(&b, &id, 80, 24).await;
        assert_eq!(fresh.screen, va.screen);
    }

    /// Titre et couleur d'onglet de `TerminalCreate` : rendus par `TerminalList`, gardés après un
    /// redémarrage du démon (pty-host gardé) ; couleur inconnue jetée, titre coupé à 128 caractères.
    #[tokio::test]
    async fn tab_hints_survive_restart() {
        let home = Home::new().await;
        let conn = home.desktop().await;
        let hinted = |title: &str, color: &str| v1::TerminalCreate {
            tab_title: title.into(),
            tab_color: color.into(),
            ..shell()
        };
        let serveur = conn
            .terminal_create(hinted("Serveur", "green"))
            .await
            .unwrap();
        let long = "a".repeat(300);
        let other = conn
            .terminal_create(hinted(&long, "chartreuse"))
            .await
            .unwrap();
        let hints = |items: Vec<v1::TerminalInfo>| -> Vec<(String, String, String)> {
            items
                .into_iter()
                .map(|t| (t.terminal_id, t.tab_title, t.tab_color))
                .collect()
        };
        let want = vec![
            (serveur.clone(), "Serveur".to_owned(), "green".to_owned()),
            (other.clone(), "a".repeat(128), String::new()),
        ];
        assert_eq!(hints(conn.terminal_list().await.unwrap()), want);
        drop(conn);

        common::stop_daemons(&home.paths);
        let conn = home.desktop().await;
        assert_eq!(hints(conn.terminal_list().await.unwrap()), want);
        for id in [serveur, other] {
            conn.terminal_kill(&id).await.unwrap();
        }
    }

    #[tokio::test]
    async fn only_pilot_resizes() {
        let home = Home::new().await;
        let a = home.desktop().await;
        let b = home.desktop().await;
        let cli = home.client(ClientKind::Cli).await;
        let id = a.terminal_create(shell()).await.unwrap();
        ready(&a, &id).await;
        let mut va = View::attach(&a, &id, 80, 24).await;
        // B s'attache avec une autre taille : il n'est pas pilote, rien ne change.
        let mut vb = View::attach(&b, &id, 100, 30).await;
        assert_eq!((vb.screen.cols, vb.screen.rows.len()), (80, 24));
        // Marqueur : la ligne tapée (`SZ:$(stty size)`) ne peut pas passer pour la réponse.
        let size = || line("echo SZ:$(stty size)");
        a.terminal_input(&id, &size()).await.unwrap();
        va.until("SZ:24 80", |s| s.contains("SZ:24 80")).await;
        // B tape : il devient pilote, sa taille s'applique.
        b.terminal_input(&id, &size()).await.unwrap();
        vb.until("SZ:30 100", |s| s.contains("SZ:30 100")).await;
        va.until("taille de B", |s| (s.cols, s.rows.len()) == (100, 30))
            .await;
        // La CLI ne redimensionne jamais, même en tapant ou en le demandant.
        let mut vc = View::attach(&cli, &id, 120, 40).await;
        cli.terminal_resize(&id, 120, 40).await.unwrap();
        cli.terminal_input(&id, &line("clear; echo SZ:$(stty size)"))
            .await
            .unwrap();
        vc.until("SZ:30 100 après clear", |s| {
            s.contains("SZ:30 100") && !s.contains("SZ:24 80")
        })
        .await;
        assert_eq!((vc.screen.cols, vc.screen.rows.len()), (100, 30));
        // A reprend la main par un redimensionnement.
        a.terminal_resize(&id, 90, 20).await.unwrap();
        a.terminal_input(&id, &size()).await.unwrap();
        va.until("SZ:20 90", |s| s.contains("SZ:20 90")).await;
    }

    #[tokio::test]
    async fn scrollback_on_demand() {
        let home = Home::new().await;
        let conn = home.desktop().await;
        let id = conn.terminal_create(shell()).await.unwrap();
        ready(&conn, &id).await;
        let mut view = View::attach(&conn, &id, 80, 24).await;
        conn.terminal_input(&id, &line("seq 1 300; echo fin-$((1+1))"))
            .await
            .unwrap();
        view.until_line("fin-2").await;
        view.settle(Duration::from_millis(300)).await;
        let reply = conn.terminal_scrollback(&id, 0, 1000).await.unwrap();
        // Compteur et époque de la réponse : ceux de la dernière image (rien n'a bougé depuis).
        assert_eq!((reply.lines_pushed, reply.epoch), view.pushed);
        assert!(reply.lines_pushed >= reply.rows.len() as u64);
        let history = reply.rows;
        assert!(
            (250..=500).contains(&history.len()),
            "{} lignes",
            history.len()
        );
        // Historique (du plus ancien au plus récent) puis écran : 1 à 300 d'affilée.
        let mut all: Vec<String> = history.iter().rev().map(row_text).collect();
        all.extend(view.screen.rows.iter().cloned());
        let start = all.iter().position(|l| l.trim_end() == "1").unwrap();
        for (n, l) in (1..=300).zip(&all[start..]) {
            assert_eq!(l.trim_end(), n.to_string());
        }
        // Une plage plus loin : la suivante.
        let next = conn.terminal_scrollback(&id, 10, 5).await.unwrap();
        assert_eq!(next.rows, history[10..15]);
    }

    /// « cible-42 », une centaine de lignes au-dessus du bas, dans l'historique : une correspondance,
    /// dont la ligne absolue désigne, à la même époque, la rangée d'historique
    /// `lines_pushed - 1 - ligne`. Assez près du bas pour être trouvée bien avant l'échéance du
    /// parcours, même en debug sur une machine chargée.
    #[tokio::test]
    async fn search_finds_history_line() {
        let home = Home::new().await;
        let conn = home.desktop().await;
        let id = conn.terminal_create(shell()).await.unwrap();
        ready(&conn, &id).await;
        let mut view = View::attach(&conn, &id, 80, 24).await;
        conn.terminal_input(
            &id,
            &line("echo cible-$((40+2)); seq 1 100; echo fin-$((1+1))"),
        )
        .await
        .unwrap();
        view.until_line("fin-2").await;
        let found = conn
            .terminal_search(&id, "cible-42", false, true)
            .await
            .unwrap();
        let [m] = found.matches.as_slice() else {
            panic!("une correspondance attendue : {found:?}")
        };
        assert!(!found.truncated);
        assert_eq!((m.start_col, m.end_line, m.end_col), (0, m.start_line, 8));
        // Les lignes absolues ne bougent pas quand d'autres entrent : un compteur relu avec la rangée
        // suffit.
        let row = loop {
            let now = conn.terminal_scrollback(&id, 0, 0).await.unwrap();
            assert_eq!(now.epoch, found.epoch);
            assert!(m.start_line < now.lines_pushed);
            let index = (now.lines_pushed - 1 - m.start_line) as u32;
            let got = conn.terminal_scrollback(&id, index, 1).await.unwrap();
            if got.lines_pushed == now.lines_pushed {
                break got.rows[0].clone();
            }
        };
        assert_eq!(row_text(&row).trim_end(), "cible-42");
        // Motif invalide, terminal inconnu : erreurs du démon.
        match conn.terminal_search(&id, "a(", true, true).await {
            Err(ClientError::Daemon(e)) => assert_eq!(e.code, "bad_request"),
            other => panic!("bad_request attendu : {other:?}"),
        }
        match conn.terminal_search("inconnu", "x", false, true).await {
            Err(ClientError::Daemon(e)) => assert_eq!(e.code, "not_found"),
            other => panic!("not_found attendu : {other:?}"),
        }
    }

    /// `yes` pendant 3 s : le démon répond vite, sa mémoire reste bornée, les images se suivent.
    #[tokio::test]
    async fn flood_keeps_daemon_responsive() {
        let _floods = FLOODS.lock().await;
        let home = Home::new().await;
        let conn = home.desktop().await;
        let pid = conn.status().await.unwrap().pid;
        let id = conn.terminal_create(shell()).await.unwrap();
        ready(&conn, &id).await;
        let mut view = View::attach(&conn, &id, 80, 24).await;
        let reader = tokio::spawn(async move {
            let start = Instant::now();
            let mut frames = 0u64;
            let mut last_seq = None;
            loop {
                match view.stream.next().await {
                    Some(TerminalUpdate::Frame(f)) => {
                        if let Some(last) = last_seq {
                            assert_eq!(f.seq, last + 1, "trou de séquence");
                        }
                        last_seq = Some(f.seq);
                        frames += 1;
                        view.screen.apply(TerminalUpdate::Frame(f));
                        if view.screen.has_line("fin-2") {
                            return (frames, start.elapsed(), view);
                        }
                    }
                    other => panic!("flux interrompu : {other:?}"),
                }
            }
        });
        let rss = || {
            let out = std::process::Command::new("ps")
                .args(["-o", "rss=", "-p", &pid.to_string()])
                .output()
                .unwrap();
            String::from_utf8_lossy(&out.stdout)
                .trim()
                .parse::<u64>()
                .unwrap()
        };
        let before = rss();
        conn.terminal_input(&id, &line("yes")).await.unwrap();
        let start = Instant::now();
        let mut worst = Duration::ZERO;
        let mut at_1s = None;
        while start.elapsed() < Duration::from_secs(3) {
            let t = Instant::now();
            timeout(Duration::from_secs(2), conn.status())
                .await
                .expect("status sans réponse")
                .unwrap();
            worst = worst.max(t.elapsed());
            if at_1s.is_none() && start.elapsed() >= Duration::from_secs(1) {
                at_1s = Some(rss());
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let at_3s = rss();
        conn.terminal_input(&id, b"\x03").await.unwrap();
        let stopped = Instant::now();
        let mut reader = reader;
        let (frames, streamed, mut view) = loop {
            // Une frappe arrivée avant que le TTY ait traité Ctrl-C est jetée avec son entrée
            // (pas de NOFLSH) : retaper jusqu'à la voir, dans la limite de `WAIT`.
            conn.terminal_input(&id, &line("echo fin-$((1+1))"))
                .await
                .unwrap();
            match timeout(Duration::from_secs(1), &mut reader).await {
                Ok(done) => break done.unwrap(),
                Err(_) => assert!(stopped.elapsed() < WAIT, "fin du flot pas vue"),
            }
        };
        let caught_up = stopped.elapsed();
        let at_1s = at_1s.unwrap();
        eprintln!(
            "flot : status au pire {worst:?}, RSS {before} Kio avant, {at_1s} Kio à 1 s, \
             {at_3s} Kio à 3 s, {frames} images en {streamed:?}, fin vue {caught_up:?} après Ctrl-C"
        );
        assert!(worst < Duration::from_millis(200), "status : {worst:?}");
        assert!(at_3s < 256 * 1024, "RSS {at_3s} Kio");
        assert!(at_3s < at_1s + 64 * 1024, "RSS {at_1s} → {at_3s} Kio");
        // Au plus une image toutes les 8 ms.
        assert!(
            frames as u128 <= streamed.as_millis() / 8 + 2,
            "{frames} images en {streamed:?}"
        );
        // Après le flot, l'écran tenu par les images est celui d'un nouvel instantané.
        view.settle(Duration::from_millis(300)).await;
        let fresh = View::attach(&conn, &id, 80, 24).await;
        assert_eq!(fresh.screen, view.screen);
    }

    /// `yes` dans un terminal : l'aller-retour d'une frappe dans un autre reste sous 300 ms.
    #[tokio::test]
    async fn output_flood_does_not_stall_other_terminal() {
        let _floods = FLOODS.lock().await;
        let home = Home::new().await;
        let conn = home.desktop().await;
        let flooder = conn.terminal_create(shell()).await.unwrap();
        ready(&conn, &flooder).await;
        let other = conn.terminal_create(shell()).await.unwrap();
        ready(&conn, &other).await;
        let mut view = View::attach(&conn, &other, 80, 24).await;
        conn.terminal_input(&flooder, &line("yes")).await.unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;
        let mut worst = Duration::ZERO;
        for n in 0..5 {
            let t = Instant::now();
            let text = line(&format!("echo rt-$(({n}+1))"));
            timeout(Duration::from_secs(2), conn.terminal_input(&other, &text))
                .await
                .expect("frappe bloquée derrière l'autre terminal")
                .unwrap();
            view.until_line(&format!("rt-{}", n + 1)).await;
            worst = worst.max(t.elapsed());
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        eprintln!("aller-retour pendant le flot : {worst:?} au pire");
        assert!(
            worst < Duration::from_millis(300),
            "aller-retour : {worst:?}"
        );
        conn.terminal_kill(&flooder).await.unwrap();
    }

    /// `kill` d'un terminal vivant : SIGHUP, sortie, puis il est oublié de lui-même, ce qui finit le
    /// flux attaché.
    #[tokio::test]
    async fn kill_ends_attached_streams() {
        let home = Home::new().await;
        let conn = home.desktop().await;
        let mut events = conn.events();
        let id = conn.terminal_create(shell()).await.unwrap();
        ready(&conn, &id).await;
        let mut view = View::attach(&conn, &id, 80, 24).await;
        conn.terminal_kill(&id).await.unwrap();
        wait_exit(&mut events, &id).await;
        view.ended().await;
        let listed = conn.terminal_list().await.unwrap();
        assert!(listed.iter().all(|t| t.terminal_id != id), "{listed:?}");
    }

    /// Un client se coupe en plein flux : l'autre continue jusqu'au bout.
    #[tokio::test]
    async fn client_drop_mid_stream() {
        let home = Home::new().await;
        let a = home.desktop().await;
        let b = home.desktop().await;
        let id = a.terminal_create(shell()).await.unwrap();
        ready(&a, &id).await;
        let mut va = View::attach(&a, &id, 80, 24).await;
        let mut vb = View::attach(&b, &id, 80, 24).await;
        b.terminal_input(&id, &line("seq 1 200000; echo fin-$((1+1))"))
            .await
            .unwrap();
        va.until("le flot commence", |s| s.rows.iter().any(|r| r.len() >= 3))
            .await;
        drop(va);
        drop(a);
        vb.until_line("fin-2").await;
        // Le démon sert toujours.
        b.status().await.unwrap();
        let again = View::attach(&b, &id, 80, 24).await;
        assert!(again.screen.has_line("fin-2"));
    }

    /// Instantané de plus de 64 Kio : plusieurs morceaux, recollés sans couper un caractère large.
    #[tokio::test]
    async fn snapshot_chunks_keep_wide_chars() {
        use nyris_protocol::v1::{request::Method, response, terminal_stream_item::Kind};
        use prost::Message;

        let home = Home::new().await;
        let conn = home.desktop().await;
        let id = conn.terminal_create(shell()).await.unwrap();
        ready(&conn, &id).await;
        let mut view = View::attach(&conn, &id, 80, 24).await;
        let wide = "日本語の文字".repeat(6);
        conn.terminal_input(
            &id,
            &line(&format!(
                "i=0; while [ $i -lt 1500 ]; do echo \"{wide} $i\"; i=$((i+1)); done; echo fin-$((1+1))"
            )),
        )
        .await
        .unwrap();
        view.until_line("fin-2").await;

        // Attache à la main pour voir les morceaux.
        let stream_id = 1_000;
        let mut rx = conn.subscribe(stream_id);
        let attach = v1::TerminalAttach {
            terminal_id: id.clone(),
            cols: 80,
            rows: 24,
            stream_id,
        };
        match conn.request(Method::TerminalAttach(attach)).await.unwrap() {
            response::Result::TerminalAttached(a) => assert_eq!(a.stream_id, stream_id),
            other => panic!("{other:?}"),
        }
        let mut bytes = Vec::new();
        let mut total = None;
        for seq in 0.. {
            let data = timeout(WAIT, rx.recv()).await.unwrap().unwrap();
            assert_eq!(data.seq, seq);
            let Some(Kind::Chunk(chunk)) = v1::TerminalStreamItem::decode(data.data.as_slice())
                .unwrap()
                .kind
            else {
                panic!("morceau attendu");
            };
            assert!(chunk.data.len() <= 64 * 1024);
            assert_eq!(chunk.index, seq as u32);
            total = Some(chunk.total);
            bytes.extend(chunk.data);
            if chunk.index + 1 == chunk.total {
                break;
            }
        }
        assert!(total.unwrap() >= 2, "{total:?} morceau(x)");
        let snapshot = v1::TerminalSnapshot::decode(bytes.as_slice()).unwrap();
        let primary = snapshot.primary.unwrap();
        let lines: Vec<String> = primary.scrollback.iter().rev().map(row_text).collect();
        let first = lines
            .iter()
            .position(|l| l.trim_end().ends_with(" 0") && l.contains('日'))
            .expect("première ligne large");
        for (n, l) in (0..1400).zip(&lines[first..]) {
            // Les cellules d'espacement des caractères larges sont des espaces.
            let text: String = l.chars().filter(|&c| c != ' ').collect();
            assert_eq!(text, format!("{}{n}", wide), "ligne {n}");
        }

        // Un même `stream_id` est refusé sur la connexion.
        let again = v1::TerminalAttach {
            terminal_id: id.clone(),
            cols: 80,
            rows: 24,
            stream_id,
        };
        assert!(conn.request(Method::TerminalAttach(again)).await.is_err());
    }

    fn rss(pid: u32) -> u64 {
        let out = std::process::Command::new("ps")
            .args(["-o", "rss=", "-p", &pid.to_string()])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().parse().unwrap()
    }

    /// Un programme inonde le terminal de requêtes sans jamais lire son entrée : les réponses en
    /// attente restent bornées, et un autre terminal accepte toujours la frappe.
    #[tokio::test]
    async fn query_flood_with_unread_stdin_is_bounded() {
        let _floods = FLOODS.lock().await;
        let home = Home::new().await;
        let conn = home.desktop().await;
        let pid = conn.status().await.unwrap().pid;
        let flood = r#"stty -echo; q=$(printf '\033[c%.0s' $(seq 1 500)); while :; do printf '%s' "$q"; done"#;
        let flooder = conn
            .terminal_create(create(&["sh", "-c", flood], 80, 24))
            .await
            .unwrap();
        let other = conn.terminal_create(shell()).await.unwrap();
        ready(&conn, &other).await;
        let mut view = View::attach(&conn, &other, 80, 24).await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        let at_1s = rss(pid);
        for n in 0..3 {
            let t = Instant::now();
            let text = line(&format!("echo autre-$(({n}+1))"));
            timeout(Duration::from_secs(2), conn.terminal_input(&other, &text))
                .await
                .expect("frappe bloquée derrière l'autre terminal")
                .unwrap();
            view.until_line(&format!("autre-{}", n + 1)).await;
            assert!(
                t.elapsed() < Duration::from_secs(2),
                "frappe : {:?}",
                t.elapsed()
            );
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        let at_3s = rss(pid);
        eprintln!("requêtes : RSS {at_1s} Kio à 1 s, {at_3s} Kio à 3 s");
        assert!(at_3s < 256 * 1024, "RSS {at_3s} Kio");
        assert!(at_3s < at_1s + 64 * 1024, "RSS {at_1s} → {at_3s} Kio");
        conn.terminal_kill(&flooder).await.unwrap();
    }

    /// Frappe qui ne s'écoule plus (pty-host suspendu par SIGSTOP) : au-delà de 1 Mio en file
    /// d'écriture du terminal, `busy` ; le démon ne garde pas tout.
    #[tokio::test]
    async fn input_backlog_is_byte_bounded() {
        let home = Home::new().await;
        let conn = home.desktop().await;
        let id = conn.terminal_create(shell()).await.unwrap();
        ready(&conn, &id).await;
        let host = home._host.0.id() as libc::pid_t;
        assert_eq!(unsafe { libc::kill(host, libc::SIGSTOP) }, 0);
        let resume = Resume(host);
        let mut accepted = 0;
        let paste = vec![b'x'; 256 * 1024];
        for _ in 0..8 {
            let input = conn.terminal_input(&id, &paste);
            match timeout(WAIT, input).await.expect("frappe sans réponse") {
                Ok(()) => accepted += 1,
                Err(e) => assert!(e.to_string().contains("busy"), "{e}"),
            }
        }
        drop(resume);
        assert_eq!(accepted, 4, "1 Mio en file au plus");
        conn.terminal_kill(&id).await.unwrap();
    }

    /// Demandeur parti pendant le `Spawn` (Ctrl-C sur `nyris term new` ; pty-host suspendu par
    /// SIGSTOP pour l'y prendre) : la création va quand même au bout, le terminal vit avec son pid.
    /// Jamais un terminal à moitié créé (pid 0), relancé ensuite comme un shell que personne n'a
    /// demandé.
    #[tokio::test]
    async fn create_survives_dropped_request() {
        let home = Home::new().await;
        let lister = home.desktop().await;
        let deadline = Instant::now() + WAIT;
        while !lister.status().await.unwrap().pty_host_alive {
            assert!(Instant::now() < deadline, "pty-host jamais attaché");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let requester = home.desktop().await;
        let host = home._host.0.id() as libc::pid_t;
        assert_eq!(unsafe { libc::kill(host, libc::SIGSTOP) }, 0);
        let resume = Resume(host);
        let request = tokio::spawn(async move { requester.terminal_create(shell()).await });
        let id = loop {
            let listed = lister.terminal_list().await.unwrap();
            if let Some(t) = listed.first() {
                assert_eq!(t.pid, 0, "{t:?}");
                break t.terminal_id.clone();
            }
            assert!(Instant::now() < deadline, "terminal jamais inscrit");
            tokio::time::sleep(Duration::from_millis(20)).await;
        };
        // Connexion du demandeur fermée en pleine création : le démon interrompt sa requête.
        request.abort();
        let _ = request.await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        drop(resume);
        let deadline = Instant::now() + WAIT;
        loop {
            let listed = lister.terminal_list().await.unwrap();
            let t = listed.iter().find(|t| t.terminal_id == id).unwrap();
            if t.pid != 0 {
                assert!(!t.exited, "{t:?}");
                break;
            }
            assert!(Instant::now() < deadline, "terminal à moitié créé : {t:?}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        lister.terminal_kill(&id).await.unwrap();
    }

    /// Relance demandée pendant une création (`Spawn` en vol, pty-host suspendu par SIGSTOP) :
    /// `starting`, rien n'est lancé ; la création va au bout avec son seul shell.
    #[tokio::test]
    async fn relaunch_during_create_is_starting() {
        let home = Home::new().await;
        let conn = home.desktop().await;
        let deadline = Instant::now() + WAIT;
        while !conn.status().await.unwrap().pty_host_alive {
            assert!(Instant::now() < deadline, "pty-host jamais attaché");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let requester = home.desktop().await;
        let host = home._host.0.id() as libc::pid_t;
        assert_eq!(unsafe { libc::kill(host, libc::SIGSTOP) }, 0);
        let resume = Resume(host);
        let request = tokio::spawn(async move { requester.terminal_create(shell()).await });
        let id = loop {
            if let Some(t) = conn.terminal_list().await.unwrap().first() {
                assert_eq!(t.pid, 0, "{t:?}");
                break t.terminal_id.clone();
            }
            assert!(Instant::now() < deadline, "terminal jamais inscrit");
            tokio::time::sleep(Duration::from_millis(20)).await;
        };
        match conn.terminal_relaunch(&id).await {
            Err(ClientError::Daemon(e)) => assert_eq!(e.code, "starting", "{e:?}"),
            other => panic!("`starting` attendu : {other:?}"),
        }
        drop(resume);
        let created = timeout(WAIT, request).await.unwrap().unwrap().unwrap();
        assert_eq!(created, id);
        let listed = conn.terminal_list().await.unwrap();
        assert_eq!(listed.len(), 1, "{listed:?}");
        assert!(listed[0].pid != 0 && !listed[0].exited, "{listed:?}");
        conn.terminal_kill(&id).await.unwrap();
    }

    /// Relance le pty-host suspendu (`SIGSTOP`) à la sortie du test, même s'il échoue avant.
    struct Resume(libc::pid_t);

    impl Drop for Resume {
        fn drop(&mut self) {
            unsafe { libc::kill(self.0, libc::SIGCONT) };
        }
    }

    /// Un redimensionnement passe même derrière plus de 1 Mio de frappe en file : il ne porte aucun
    /// octet.
    #[tokio::test]
    async fn resize_passes_a_full_input_backlog() {
        let home = Home::new().await;
        let conn = home.desktop().await;
        let id = conn.terminal_create(shell()).await.unwrap();
        ready(&conn, &id).await;
        let resume = Resume(home._host.0.id() as libc::pid_t);
        assert_eq!(unsafe { libc::kill(resume.0, libc::SIGSTOP) }, 0);
        // Une frappe seule passe toujours, même au-delà de la borne.
        let paste = vec![b'x'; 2 * 1024 * 1024];
        timeout(WAIT, conn.terminal_input(&id, &paste))
            .await
            .unwrap()
            .unwrap();
        let resize = timeout(WAIT, conn.terminal_resize(&id, 100, 30)).await;
        drop(resume);
        resize.expect("redimensionnement sans réponse").unwrap();
        conn.terminal_kill(&id).await.unwrap();
    }

    /// Lignes pleines d'accents combinants : la réponse d'historique reste sous 4 Mio (le client
    /// redemande la suite) et la connexion survit.
    #[tokio::test]
    async fn scrollback_of_combining_heavy_rows_stays_under_budget() {
        use prost::Message;

        let home = Home::new().await;
        let conn = home.desktop().await;
        let mut events = conn.events();
        // 999 cellules de `e` suivi de 30 accents aigus (U+0301), 360 lignes, puis sortie.
        let cell = format!("e{}", "\\314\\201".repeat(30));
        let script = format!(
            "l=$(printf '{cell}%.0s' $(seq 1 999)); i=0; \
             while [ $i -lt 360 ]; do echo \"$l\"; i=$((i+1)); done; exit 5"
        );
        let id = conn
            .terminal_create(create(&["sh", "-c", &script], 1000, 50))
            .await
            .unwrap();
        assert_eq!(wait_exit(&mut events, &id).await, Some(5));
        let rows = timeout(WAIT, conn.terminal_scrollback(&id, 0, 500))
            .await
            .expect("réponse d'historique : connexion coupée ?")
            .unwrap()
            .rows;
        let size: usize = rows.iter().map(|r| r.encoded_len()).sum();
        assert!(size <= 4 * 1024 * 1024, "{size} octets");
        assert!((50..300).contains(&rows.len()), "{} lignes", rows.len());
        // 15 accents au plus par cellule.
        let text = row_text(&rows[0]);
        let cells: Vec<usize> = text
            .trim_end()
            .split('e')
            .skip(1)
            .map(|accents| accents.chars().count())
            .collect();
        assert!(
            cells.len() > 900 && cells.iter().all(|&n| n == 15),
            "{cells:?}"
        );
        // La suite, à la demande.
        let rest = conn
            .terminal_scrollback(&id, rows.len() as u32, 500)
            .await
            .unwrap();
        assert!(!rest.rows.is_empty());
        conn.status().await.unwrap();
    }

    /// Sans client attaché, l'émulateur du démon répond à `CSI c` (DA) dans le PTY.
    #[tokio::test]
    async fn replies_reach_pty() {
        let home = Home::new().await;
        let conn = home.desktop().await;
        let mut events = conn.events();
        let script = r#"stty raw -echo; printf '\033[c'; r=$(dd bs=1 count=5 2>/dev/null); case "$r" in *'[?6c') exit 7;; *) exit 1;; esac"#;
        let id = conn
            .terminal_create(create(&["sh", "-c", script], 80, 24))
            .await
            .unwrap();
        assert_eq!(wait_exit(&mut events, &id).await, Some(7));
    }

    /// Images reçues jusqu'à ce que `done` soit vrai pour l'une d'elles (comprise), appliquées à l'écran.
    async fn frames_until(
        view: &mut View,
        what: &str,
        done: impl Fn(&v1::Frame) -> bool,
    ) -> Vec<v1::Frame> {
        let deadline = Instant::now() + WAIT;
        let mut frames = Vec::new();
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match timeout(left, view.stream.next()).await {
                Ok(Some(TerminalUpdate::Frame(f))) => {
                    let last = done(&f);
                    frames.push(f.clone());
                    view.screen.apply(TerminalUpdate::Frame(f));
                    if last {
                        return frames;
                    }
                }
                Ok(other) => panic!("image attendue ({what}) : {other:?}"),
                Err(_) => panic!("{what} : pas vu en {WAIT:?}, écran :\n{:#?}", view.screen),
            }
        }
    }

    /// Historique plein (5000 lignes) : une ligne de plus défile exactement, sans remise à zéro.
    #[tokio::test]
    async fn full_history_scrolls_exactly() {
        let home = Home::new().await;
        let conn = home.desktop().await;
        let id = conn.terminal_create(shell()).await.unwrap();
        ready(&conn, &id).await;
        let mut view = View::attach(&conn, &id, 80, 24).await;
        conn.terminal_input(&id, &line("seq 1 6000")).await.unwrap();
        view.until_line("6000").await;
        view.settle(Duration::from_millis(300)).await;
        conn.terminal_input(&id, &line("echo x")).await.unwrap();
        let frames = frames_until(&mut view, "x", |f| {
            f.rows.iter().any(|r| {
                r.row
                    .as_ref()
                    .is_some_and(|r| row_text(r).trim_end() == "x")
            })
        })
        .await;
        assert!(frames.iter().all(|f| !f.history_reset), "{frames:#?}");
        let scrolled: u32 = frames.iter().map(|f| f.scrolled_into_history).sum();
        assert!(scrolled >= 1, "{frames:#?}");
    }

    /// Une couleur de palette posée par l'application (OSC 4) part dans une image, liste complète.
    #[tokio::test]
    async fn color_override_reaches_frame() {
        let home = Home::new().await;
        let conn = home.desktop().await;
        let id = conn.terminal_create(shell()).await.unwrap();
        ready(&conn, &id).await;
        let mut view = View::attach(&conn, &id, 80, 24).await;
        conn.terminal_input(&id, &line(r"printf '\033]4;1;rgb:12/34/56\007'"))
            .await
            .unwrap();
        let frames = frames_until(&mut view, "couleur", |f| f.colors_changed).await;
        let colors = &frames.last().unwrap().colors;
        assert_eq!(
            colors,
            &[v1::ColorOverride {
                index: 1,
                rgb: 0x12_3456
            }]
        );
    }

    /// `^L` ne part au PTY que si le shell est à son invite (dernier repère OSC 133 A ou B) : sans
    /// repère, le premier octet lu est la frappe qui suit l'effacement ; après `133;A`, c'est `^L`.
    #[tokio::test]
    async fn clear_writes_ff_only_at_prompt() {
        let home = Home::new().await;
        let conn = home.desktop().await;
        let mut events = conn.events();
        let script = "stty raw -echo; printf 'pret\\r\\n'; \
                      c=$(dd bs=1 count=1 2>/dev/null | od -An -tx1); printf 'lu1=%s\\r\\n' $c; \
                      printf '\\033]133;A\\007'; \
                      c=$(dd bs=1 count=1 2>/dev/null | od -An -tx1); printf 'lu2=%s\\r\\n' $c; \
                      exec sleep 600";
        let id = conn
            .terminal_create(create(&["sh", "-c", script], 80, 24))
            .await
            .unwrap();
        let mut view = View::attach(&conn, &id, 80, 24).await;
        view.until_line("pret").await;
        conn.terminal_clear(&id).await.unwrap();
        conn.terminal_input(&id, b"x").await.unwrap();
        view.until_line("lu1=78").await;
        timeout(WAIT, async {
            loop {
                if let Some(v1::event::Kind::TerminalCommand(c)) = events.recv().await.unwrap().kind
                    && c.terminal_id == id
                    && c.phase() == v1::CommandPhase::Prompt
                {
                    return;
                }
            }
        })
        .await
        .expect("repère 133;A");
        conn.terminal_clear(&id).await.unwrap();
        view.until_line("lu2=0c").await;
        conn.terminal_kill(&id).await.unwrap();
    }

    /// `terminal.scrollback` de `settings.json` borne l'historique d'un terminal créé ensuite, et
    /// l'instantané porte la limite.
    #[tokio::test]
    async fn scrollback_setting_caps_history() {
        let home = Home::new().await;
        std::fs::create_dir_all(&home.paths.data_dir).unwrap();
        std::fs::write(
            home.paths.settings_path(),
            r#"{"terminal":{"scrollback":100}}"#,
        )
        .unwrap();
        let conn = home.desktop().await;
        let id = conn.terminal_create(shell()).await.unwrap();
        ready(&conn, &id).await;
        let mut view = View::attach(&conn, &id, 80, 24).await;
        conn.terminal_input(&id, &line("seq 1 500")).await.unwrap();
        view.until_line("500").await;
        let mut stream = conn.terminal_attach(&id, 0, 0).await.unwrap();
        let Some(TerminalUpdate::Snapshot(s)) = timeout(WAIT, stream.next()).await.unwrap() else {
            panic!("instantané attendu");
        };
        assert_eq!(s.scrollback_limit, Some(100));
        let history = s.primary.unwrap_or_default().scrollback.len();
        assert_eq!(history, 100);
        conn.terminal_kill(&id).await.unwrap();
    }

    /// Un lien OSC 8 imprimé par le shell arrive aux clients : dans l'image qui montre la ligne, puis
    /// dans un instantané neuf, avec sa cible sur les seules cellules du texte lié.
    #[tokio::test]
    async fn osc8_link_reaches_row() {
        let home = Home::new().await;
        let conn = home.desktop().await;
        let id = conn.terminal_create(shell()).await.unwrap();
        ready(&conn, &id).await;
        let mut view = View::attach(&conn, &id, 80, 24).await;
        // BEL plutôt que ST : pas de `\\` à citer sous dash.
        conn.terminal_input(
            &id,
            &line("printf '\\033]8;;https://a.b/c\\007lien\\033]8;;\\007 fin-%s\\n' $((1+1))"),
        )
        .await
        .unwrap();
        fn linked(row: &v1::Row) -> Vec<(&str, Option<&str>)> {
            nyris_protocol::term::cells(row)
                .iter()
                .map(|c| (c.text, c.link))
                .collect()
        }
        let mut expected = Vec::new();
        for c in ["l", "i", "e", "n"] {
            expected.push((c, Some("https://a.b/c")));
        }
        for c in [" ", "f", "i", "n", "-", "2"] {
            expected.push((c, None));
        }
        let deadline = Instant::now() + WAIT;
        let row = loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match timeout(left, view.stream.next()).await {
                Ok(Some(TerminalUpdate::Frame(f))) => {
                    let found = f
                        .rows
                        .iter()
                        .filter_map(|r| r.row.clone())
                        .find(|r| row_text(r).trim_end() == "lien fin-2");
                    if let Some(row) = found {
                        break row;
                    }
                }
                other => panic!("image avec le lien attendue : {other:?}"),
            }
        };
        assert_eq!(row.links, ["https://a.b/c"]);
        assert_eq!(linked(&row), expected);

        let mut stream = conn.terminal_attach(&id, 0, 0).await.unwrap();
        let Some(TerminalUpdate::Snapshot(s)) = timeout(WAIT, stream.next()).await.unwrap() else {
            panic!("instantané attendu");
        };
        let rows = s.primary.unwrap_or_default().rows;
        let row = rows
            .iter()
            .find(|r| row_text(r).trim_end() == "lien fin-2")
            .expect("ligne du lien dans l'instantané");
        assert_eq!(linked(row), expected);
        conn.terminal_kill(&id).await.unwrap();
    }
}

/// Plafond `terminal.max_terminals` à 2 : de trois créations simultanées, une seule est refusée
/// (`limit`), avant toute écriture : deux terminaux listés, deux dossiers.
#[tokio::test]
async fn create_over_limit_refused() {
    let home = Home::new().await;
    std::fs::create_dir_all(&home.paths.data_dir).unwrap();
    std::fs::write(
        home.paths.settings_path(),
        r#"{"terminal":{"max_terminals":2}}"#,
    )
    .unwrap();
    let conn = home.desktop().await;
    let (a, b, c) = tokio::join!(
        conn.terminal_create(shell()),
        conn.terminal_create(shell()),
        conn.terminal_create(shell()),
    );
    let mut created = Vec::new();
    let mut refused = Vec::new();
    for result in [a, b, c] {
        match result {
            Ok(id) => created.push(id),
            Err(e) => refused.push(e.to_string()),
        }
    }
    assert_eq!(created.len(), 2, "{refused:?}");
    assert!(
        refused[0].contains("limit")
            && refused[0].contains("2 terminaux ouverts, le maximum : fermez-en un d'abord"),
        "{refused:?}"
    );
    assert_eq!(conn.terminal_list().await.unwrap().len(), 2);
    let dirs = std::fs::read_dir(home.paths.terminals_dir())
        .unwrap()
        .count();
    assert_eq!(dirs, 2);
    for id in created {
        conn.terminal_kill(&id).await.unwrap();
    }
}

/// Le pty-host tient son journal à côté de celui du démon : `logs/pty-host.log.AAAA-MM-JJ`, ouvert
/// avant qu'il écoute.
#[tokio::test]
async fn pty_host_writes_its_log() {
    let home = Home::new().await;
    let logs: Vec<String> = std::fs::read_dir(&home.paths.logs_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("pty-host.log."))
        .collect();
    assert!(!logs.is_empty(), "{logs:?}");
}

/// Fermeture d'un terminal : tout l'arbre du shell (`pty.kill_tree.v1`). Les processus suivis sont
/// identifiés par PID et instant de départ (`ps -o lstart=`) : le test ne tue que les siens.
#[cfg(unix)]
mod kill_tree {
    use std::path::Path;
    use std::process::Command;

    use super::*;

    /// Délai de la fermeture : 2 s de grâce avant SIGKILL, et de la marge.
    const GONE_WITHIN: Duration = Duration::from_secs(5);

    /// Instant de départ du processus `pid` s'il vit (zombie compris comme disparu).
    fn started(pid: i32) -> Option<String> {
        let out = Command::new("ps")
            .args(["-o", "stat=,lstart=", "-p", &pid.to_string()])
            .output()
            .ok()?;
        let out = String::from_utf8(out.stdout).ok()?;
        let (stat, start) = out.trim().split_once(char::is_whitespace)?;
        (!stat.starts_with('Z')).then(|| start.trim().to_owned())
    }

    /// Processus lancé dans le terminal par le test ; tué à la destruction (son groupe compris),
    /// seulement s'il a toujours la même identité.
    struct Spawned {
        pid: i32,
        start: String,
    }

    impl Spawned {
        /// Attend que le shell ait écrit le PID (ligne complète) dans `file`.
        async fn read(file: &Path) -> Spawned {
            let deadline = Instant::now() + WAIT;
            loop {
                let text = std::fs::read_to_string(file).unwrap_or_default();
                if let Some(pid) = text.strip_suffix('\n').and_then(|t| t.parse().ok()) {
                    // Jamais `kill(-1)` ni `kill(0)` à la destruction.
                    assert!(pid > 1, "PID lu : {pid}");
                    let start = started(pid).expect("processus suivi déjà sorti");
                    return Spawned { pid, start };
                }
                assert!(Instant::now() < deadline, "{} jamais écrit", file.display());
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }

        fn alive(&self) -> bool {
            started(self.pid).as_ref() == Some(&self.start)
        }

        /// Attend la disparition du processus, `limit` au plus ; rend `false` s'il vit encore.
        async fn gone_within(&self, limit: Duration) -> bool {
            let deadline = Instant::now() + limit;
            while self.alive() {
                if Instant::now() >= deadline {
                    return false;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            true
        }
    }

    impl Drop for Spawned {
        fn drop(&mut self) {
            if self.alive() {
                // SAFETY: `kill(2)` n'a pas de précondition mémoire ; identité vérifiée juste avant.
                unsafe {
                    libc::kill(-self.pid, libc::SIGKILL);
                    libc::kill(self.pid, libc::SIGKILL);
                }
            }
        }
    }

    /// Commande qui lance au premier plan un petit-enfant qui ignore SIGHUP et écrit son PID : `exec`,
    /// le PID suivi est le `sleep` lui-même (SIGHUP reste ignoré à travers `exec`).
    fn hup_ignorer(file: &Path) -> String {
        format!(
            "sh -c 'trap \"\" HUP; echo $$ > {}; exec sleep 300'",
            file.display()
        )
    }

    /// Un petit-enfant qui ignore SIGHUP disparaît dans les 5 s après la fermeture du terminal.
    #[tokio::test]
    async fn kill_tree_reaps_grandchild() {
        let home = Home::new().await;
        let files = tempfile::tempdir().unwrap();
        let pid_file = files.path().join("pid");
        let conn = home.desktop().await;
        let id = conn.terminal_create(shell()).await.unwrap();
        ready(&conn, &id).await;
        conn.terminal_input(&id, &line(&hup_ignorer(&pid_file)))
            .await
            .unwrap();
        let grandchild = Spawned::read(&pid_file).await;
        conn.terminal_kill(&id).await.unwrap();
        assert!(
            grandchild.gone_within(GONE_WITHIN).await,
            "petit-enfant {} vivant {GONE_WITHIN:?} après la fermeture",
            grandchild.pid
        );
    }

    /// Un shell qui ignore SIGHUP est tué (SIGKILL) après la grâce : le terminal sort quand même.
    #[tokio::test]
    async fn shell_ignoring_hup_is_killed_after_grace() {
        let home = Home::new().await;
        let files = tempfile::tempdir().unwrap();
        let pid_file = files.path().join("shell");
        let conn = home.desktop().await;
        let mut events = conn.events();
        let id = conn.terminal_create(shell()).await.unwrap();
        ready(&conn, &id).await;
        let command = format!("trap '' HUP; echo $$ > {}", pid_file.display());
        conn.terminal_input(&id, &line(&command)).await.unwrap();
        let shell = Spawned::read(&pid_file).await;
        conn.terminal_kill(&id).await.unwrap();
        assert!(
            shell.gone_within(GONE_WITHIN).await,
            "shell {} vivant {GONE_WITHIN:?} après la fermeture",
            shell.pid
        );
        wait_exit(&mut events, &id).await;
    }

    /// Une tâche `nohup` d'arrière-plan (son propre groupe) survit à la fermeture : vivante une fois
    /// le petit-enfant du premier plan tué par le même passage.
    #[tokio::test]
    async fn nohup_background_job_survives() {
        let home = Home::new().await;
        let files = tempfile::tempdir().unwrap();
        let (bg_file, fg_file) = (files.path().join("bg"), files.path().join("fg"));
        let conn = home.desktop().await;
        let id = conn.terminal_create(shell()).await.unwrap();
        ready(&conn, &id).await;
        let command = format!(
            "set -m; nohup sleep 300 >/dev/null 2>&1 & echo $! > {}; {}",
            bg_file.display(),
            hup_ignorer(&fg_file)
        );
        conn.terminal_input(&id, &line(&command)).await.unwrap();
        let background = Spawned::read(&bg_file).await;
        let foreground = Spawned::read(&fg_file).await;
        conn.terminal_kill(&id).await.unwrap();
        assert!(
            foreground.gone_within(GONE_WITHIN).await,
            "premier plan {} vivant {GONE_WITHIN:?} après la fermeture",
            foreground.pid
        );
        assert!(background.alive(), "tâche nohup {} tuée", background.pid);
    }
}

/// Tests qui inondent un terminal (`yes`, requêtes en boucle) : un à la fois. Ensemble, sur les 3 ou 4
/// cœurs d'une machine de CI, ils se volent le processeur et faussent les latences que chacun mesure
/// (aller-retour d'une frappe, `status`).
#[cfg(unix)]
static FLOODS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// `terminal.shell` (nom cherché dans le `PATH`) et `terminal.shell_args` : un terminal créé sans
/// commande lance le shell réglé avec ses arguments. `$((6*7))` : seule l'exécution par le shell
/// affiche `nyris-42`.
#[cfg(unix)]
#[tokio::test]
async fn configured_shell_runs_with_args() {
    let home = Home::new().await;
    std::fs::create_dir_all(&home.paths.data_dir).unwrap();
    std::fs::write(
        home.paths.settings_path(),
        r#"{"terminal":{"shell":"sh","shell_args":["-c","echo nyris-$((6*7)); exec cat"]}}"#,
    )
    .unwrap();
    let conn = home.desktop().await;
    let id = conn.terminal_create(create(&[], 80, 24)).await.unwrap();
    let mut view = View::attach(&conn, &id, 80, 24).await;
    view.until_line("nyris-42").await;
    conn.terminal_kill(&id).await.unwrap();
}

/// Fins de ligne de ConPTY, à 80 colonnes, vues par l'émulateur du démon sans correctif : une ligne
/// longue reste entière, une ligne pleine suivie d'une vraie fin de ligne reste coupée (le recollage des
/// `\r\n` à la marge, essayé en J2c2 tâche 5, la fusionnait). Un échec imprime l'écran (lignes logiques,
/// puis chaque rangée avec son drapeau de repli).
#[cfg(windows)]
mod conpty_lines {
    use nyris_protocol::term::logical_lines;

    use super::*;

    /// Historique puis écran du premier instantané servi.
    async fn rows(conn: &Connection, id: &str) -> Vec<v1::Row> {
        let mut stream = conn.terminal_attach(id, 0, 0).await.unwrap();
        let Some(TerminalUpdate::Snapshot(s)) = timeout(WAIT, stream.next()).await.unwrap() else {
            panic!("instantané attendu");
        };
        let grid = s.primary.unwrap_or_default();
        grid.scrollback.into_iter().rev().chain(grid.rows).collect()
    }

    /// Attend que les lignes logiques satisfassent `done` ; sinon échoue en montrant l'écran.
    async fn until_lines(
        conn: &Connection,
        id: &str,
        what: &str,
        done: impl Fn(&[String]) -> bool,
    ) {
        let deadline = Instant::now() + WAIT;
        loop {
            let rows = rows(conn, id).await;
            let lines = logical_lines(&rows, 80);
            if done(&lines) {
                return;
            }
            if Instant::now() >= deadline {
                let raw: Vec<String> = rows
                    .iter()
                    .map(|r| format!("{} {:?}", if r.wrapped { "~" } else { "|" }, row_text(r)))
                    .collect();
                panic!(
                    "{what} : pas vu en {WAIT:?}\nlignes logiques : {lines:#?}\nrangées (~ repliée) : {raw:#?}"
                );
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// Une ligne de 200 caractères, repliée par ConPTY, revient en une seule ligne logique.
    #[tokio::test]
    async fn long_line_is_one_logical_line() {
        let home = Home::new().await;
        let conn = home.desktop().await;
        let id = conn.terminal_create(shell()).await.unwrap();
        ready(&conn, &id).await;
        let long = "x".repeat(200);
        conn.terminal_input(&id, &line(&format!("echo {long}")))
            .await
            .unwrap();
        until_lines(&conn, &id, "ligne de 200 caractères entière", |l| {
            l.contains(&long)
        })
        .await;
        conn.terminal_kill(&id).await.unwrap();
    }

    /// Une ligne d'exactement 80 caractères suivie d'une vraie fin de ligne reste coupée de la suivante.
    #[tokio::test]
    async fn full_width_line_then_newline_stays_two_lines() {
        let home = Home::new().await;
        let conn = home.desktop().await;
        let id = conn.terminal_create(shell()).await.unwrap();
        ready(&conn, &id).await;
        let full = "y".repeat(80);
        conn.terminal_input(&id, &line(&format!("echo {full}& echo b")))
            .await
            .unwrap();
        until_lines(
            &conn,
            &id,
            "80 caractères puis « b », deux lignes",
            |l| l.windows(2).any(|w| w[0] == full && w[1] == "b"),
        )
        .await;
        conn.terminal_kill(&id).await.unwrap();
    }
}
