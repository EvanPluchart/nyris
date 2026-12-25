//! Git de J5 : exécuteur, files d'admission, configuration exécutable et approbation par emplacement,
//! version exigée (spec J5 §5.2).

pub(crate) mod admission;
pub(crate) mod config;
// ponytail: en partie sans appelant hors des tests jusqu'aux tâches 4 à 7 de J5a, qui le consomment ;
// retirer alors.
#[allow(dead_code)]
pub(crate) mod exec;
pub(crate) mod version;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, OnceLock};

use admission::Admission;
use config::{Classified, Neutral};
use nyris_protocol::v1;

use crate::db::now_ms;
use crate::projects::discovery::db_err;
use crate::projects::operations::OpCtx;
use crate::projects::{Projects, err, trust};

/// Sorte de `HookTrust` d'une approbation d'emplacement : `file` = identifiant du checkout.
pub(crate) const GIT_CHECKOUT: &str = "git-checkout";

/// Admission de tous les git de J5 du démon.
pub(crate) fn admission() -> &'static Admission {
    static ADMISSION: LazyLock<Admission> = LazyLock::new(Admission::default);
    &ADMISSION
}

/// État git du démon (`Projects.scm`).
#[derive(Default)]
pub(crate) struct Scm {
    /// Dernier relevé de chaque checkout : rempli par chaque relevé (`read_location`, création par Nyris),
    /// jamais par la construction de l'instantané.
    trust: Mutex<HashMap<String, v1::GitTrust>>,
    /// `git --version`, lu une fois.
    version: OnceLock<Option<(u32, u32, u32)>>,
}

impl Scm {
    /// Relevé connu du checkout (`Checkout.git_trust`) ; absent tant qu'aucun relevé.
    pub(crate) fn trust_of(&self, checkout_id: &str) -> Option<v1::GitTrust> {
        self.lock().get(checkout_id).cloned()
    }

    /// Version de git du démon, lue au premier appel (au démarrage).
    pub(crate) fn git_version(&self) -> Option<(u32, u32, u32)> {
        *self.version.get_or_init(version::detect)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, v1::GitTrust>> {
        self.trust.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Retient le relevé `c` du checkout ; vrai s'il change ce que l'instantané montre.
    fn remember(&self, checkout_id: &str, c: &Classified, approved: bool) -> bool {
        let trust = v1::GitTrust {
            hooks: c.hooks.clone(),
            keys: c
                .keys
                .iter()
                .map(|e| v1::GitTrustKey {
                    key: e.key.clone(),
                    value: e.value.clone(),
                    origin: e.origin.clone(),
                })
                .collect(),
            approved,
            hash: c.hash(),
        };
        self.lock().insert(checkout_id.to_owned(), trust.clone()) != Some(trust)
    }

    /// `hash` vient d'être approuvée pour le checkout : le relevé connu, s'il a cette empreinte, l'est.
    pub(crate) fn approved(&self, checkout_id: &str, hash: &str) {
        if let Some(t) = self.lock().get_mut(checkout_id)
            && t.hash == hash
        {
            t.approved = true;
        }
    }
}

/// Neutralisation des git d'un emplacement : approuvé, aucune ; sinon `neutralize`.
pub(crate) fn background_args(c: &Classified, approved: bool) -> Neutral {
    if approved {
        Neutral::default()
    } else {
        config::neutralize(c)
    }
}

/// Lecteur d'un espace (J5b, J5c) : son relevé et la neutralisation de ses git.
pub(crate) struct Reader {
    pub path: PathBuf,
    pub checkout_id: String,
    pub classified: Classified,
    pub approved: bool,
    pub neutral: Neutral,
}

/// `Reader` de l'espace `workspace_id` : version de git, relevé, neutralisation. Jamais
/// `git_trust_required` : une lecture neutralise au lieu de demander.
// ponytail: sans appelant hors des tests jusqu'à la tâche 4 (lectures de statut).
#[allow(dead_code)]
pub(crate) async fn reader(ctx: &OpCtx, workspace_id: &str) -> Result<Reader, v1::Error> {
    let (path, checkout_id) = workspace_location(ctx, workspace_id)?;
    read_location(&ctx.projects, path, checkout_id).await
}

/// Dossier et checkout de l'espace `workspace_id`, git assez récent.
fn workspace_location(ctx: &OpCtx, workspace_id: &str) -> Result<(PathBuf, String), v1::Error> {
    version::require_git(ctx.projects.scm.git_version())?;
    let (path, checkout_id) = {
        let db = ctx.projects.db();
        let workspaces = db.workspaces().map_err(db_err)?;
        let w = workspaces
            .into_iter()
            .find(|w| w.id == workspace_id && w.gone_at.is_none())
            .ok_or_else(|| {
                err(
                    "unknown_workspace",
                    format!("unknown workspace {workspace_id}"),
                )
            })?;
        let checkout_id = w.checkout_id.ok_or_else(|| {
            err(
                "not_a_git_repository",
                format!("workspace {workspace_id} is a folder"),
            )
        })?;
        (PathBuf::from(w.path), checkout_id)
    };
    Ok((path, checkout_id))
}

/// `Reader` de `path`, espace du checkout `checkout_id` (sans contrôle de version : la création d'un
/// espace, en J3, s'en sert aussi). Le relevé met à jour `Checkout.git_trust`. Non approuvé avec une clé
/// que Nyris ne sait pas neutraliser : `git_config_unknown`, aucun git ne doit tourner là.
pub(crate) async fn read_location(
    projects: &Projects,
    path: PathBuf,
    checkout_id: String,
) -> Result<Reader, v1::Error> {
    let r = located(projects, path, checkout_id).await?;
    // Git sans `GIT_NO_LAZY_FETCH` : l'`uploadpack` local d'un clone partiel tournerait à la demande.
    let lazy = !projects
        .scm
        .git_version()
        .is_some_and(version::honours_no_lazy_fetch);
    let lazy = r.classified.lazy_uploadpack().filter(|_| lazy);
    if let Some(e) = r.classified.unknown().or(lazy).filter(|_| !r.approved) {
        return Err(err(
            "git_config_unknown",
            format!(
                "unapproved repository sets {}, which Nyris cannot neutralize: approve it first",
                e.key
            ),
        ));
    }
    Ok(r)
}

/// `Neutral::env` des emplacements `paths` du checkout `checkout_id` réunis (le checkout principal et un
/// worktree lié, qui a sa configuration de portée `worktree`) ; vide si tous sont approuvés. Un refus de
/// `read_location` refuse tout.
pub(crate) async fn neutral_env(
    projects: &Projects,
    paths: &[&Path],
    checkout_id: &str,
) -> Result<Vec<(String, String)>, v1::Error> {
    let mut union: Option<Neutral> = None;
    for path in paths {
        let r = read_location(projects, path.to_path_buf(), checkout_id.to_owned()).await?;
        if !r.approved {
            let n = union.get_or_insert_with(Neutral::default);
            n.config.extend(r.neutral.config);
            n.env.extend(r.neutral.env);
        }
    }
    Ok(union.map(|n| n.env()).unwrap_or_default())
}

/// Relevé, approbation et neutralisation de `path`, sans refus.
async fn located(
    projects: &Projects,
    path: PathBuf,
    checkout_id: String,
) -> Result<Reader, v1::Error> {
    let classified = config::classify(&path).await?;
    let hash = classified.hash();
    let approved = trust::is_trusted(
        &projects.db(),
        &checkout_id,
        &checkout_id,
        GIT_CHECKOUT,
        &hash,
    );
    if projects.scm.remember(&checkout_id, &classified, approved) {
        projects.changed();
    }
    let neutral = background_args(&classified, approved);
    Ok(Reader {
        path,
        checkout_id,
        classified,
        approved,
        neutral,
    })
}

/// Espace d'un geste (commit, push, pull…) : ses crochets et sa configuration tournent.
// ponytail: sans appelant hors des tests jusqu'aux gestes de J5a (tâches 6 et 7).
#[allow(dead_code)]
#[derive(Debug)]
pub(crate) struct Gesture {
    pub path: PathBuf,
    pub checkout_id: String,
    pub classified: Classified,
}

/// `reader`, puis `git_trust_required` si l'emplacement lance des commandes sans être approuvé.
#[allow(dead_code)]
pub(crate) async fn gesture_guard(ctx: &OpCtx, workspace_id: &str) -> Result<Gesture, v1::Error> {
    let (path, checkout_id) = workspace_location(ctx, workspace_id)?;
    // Une clé inconnue est dans `keys` : le geste demande l'approbation, qui la couvre.
    let r = located(&ctx.projects, path, checkout_id).await?;
    if !r.classified.is_empty() && !r.approved {
        return Err(err(
            "git_trust_required",
            "this repository runs commands: approve it first",
        ));
    }
    Ok(Gesture {
        path: r.path,
        checkout_id: r.checkout_id,
        classified: r.classified,
    })
}

/// Emplacement créé par Nyris (clone, `git init`) : approuvé dès sa création, relevé `c` pris avant. Sous
/// la barrière d'écriture. Base illisible : journalisé, l'emplacement reste à approuver.
pub(crate) fn approve_created(projects: &Projects, checkout_id: &str, c: &Classified) {
    let saved =
        projects
            .db()
            .trust_add(checkout_id, checkout_id, GIT_CHECKOUT, &c.hash(), now_ms());
    match saved {
        Ok(()) => {
            projects.scm.remember(checkout_id, c, true);
        }
        Err(e) => tracing::error!(checkout_id, error = %e, "created location not approved"),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::*;
    use crate::projects::create::tests::project;
    use crate::projects::git::set_env;
    use crate::projects::test_git::{isolated_env, repo, sh_git};
    use crate::scm::admission::Queue;
    use crate::scm::exec::{GitCmd, Kind};

    /// Dépôt `src`, son clone `clone` (emplacement `c` du projet `p`), git isolé.
    struct Bench {
        dir: tempfile::TempDir,
        src: PathBuf,
        clone: PathBuf,
        projects: Arc<Projects>,
    }

    fn bench() -> Bench {
        let dir = tempfile::tempdir().unwrap();
        let src = repo(dir.path());
        let mut env = isolated_env(dir.path());
        // Aucun mandataire de la machine entre git et le serveur du test.
        for var in ["no_proxy", "NO_PROXY"] {
            env.push((var.into(), "127.0.0.1".into()));
        }
        set_env(env);
        sh_git(dir.path(), &["clone", "-q", src.to_str().unwrap(), "clone"]);
        let clone = dir.path().join("clone");
        let projects = project(dir.path(), "git", &clone);
        Bench {
            dir,
            src,
            clone,
            projects,
        }
    }

    impl Bench {
        fn marker(&self, name: &str) -> PathBuf {
            self.dir.path().join(name)
        }

        /// `touch '<marqueur>'`.
        fn touch(&self, name: &str) -> String {
            format!("touch '{}'", self.marker(name).display())
        }

        /// Script exécutable `path` qui touche `name` (et réussit : un crochet `reference-transaction` en
        /// échec annulerait la mise à jour des références).
        fn script(&self, path: &Path, name: &str) {
            use std::os::unix::fs::PermissionsExt;
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, format!("#!/bin/sh\n{}\n", self.touch(name))).unwrap();
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        fn config(&self, key: &str, value: &str) {
            sh_git(&self.clone, &["config", key, value]);
        }

        /// `git <args>` réseau dans `at` (`c`), par le chemin de J5 : relevé, approbation, neutralisation.
        /// Un commit de plus de chaque côté d'abord : fetch et push ont de quoi faire. Vrai si `name` a
        /// été touché.
        async fn ran(&self, at: &Path, approve: bool, args: &[&str], name: &str) -> bool {
            sh_git(&self.src, &["commit", "-q", "--allow-empty", "-m", "amont"]);
            sh_git(
                at,
                &["commit", "-q", "--allow-empty", "--no-verify", "-m", "ici"],
            );
            for m in ["L", "G", name] {
                let _ = std::fs::remove_file(self.marker(m));
            }
            let hash = config::classify(at).await.unwrap().hash();
            {
                let db = self.projects.db();
                if approve {
                    db.trust_add("c", "c", GIT_CHECKOUT, &hash, 1).unwrap();
                } else {
                    db.conn().execute("DELETE FROM hook_trust", []).unwrap();
                }
            }
            let r = read_location(&self.projects, at.to_path_buf(), "c".into())
                .await
                .unwrap();
            assert_eq!(r.approved, approve);
            assert!(!r.classified.is_empty());
            let mut cmd = GitCmd::new(at, Queue::Interactive, Kind::Net, args);
            r.neutral.apply(&mut cmd);
            let _ = cmd.run(None, |_| {}).await;
            self.marker(name).exists()
        }

        /// Non approuvé : `name` jamais touché ; approuvé : touché (la clé tourne bien pour `args`).
        async fn neutralized(&self, args: &[&str], name: &str) {
            self.neutralized_in(&self.clone, args, name).await;
        }

        async fn neutralized_in(&self, at: &Path, args: &[&str], name: &str) {
            assert!(
                !self.ran(at, false, args, name).await,
                "{name} lancé, non approuvé"
            );
            assert!(
                self.ran(at, true, args, name).await,
                "{name} pas lancé, approuvé"
            );
        }
    }

    /// Serveur http qui répond 401 à tout (git demande alors ses aides d'identifiants), jusqu'à sa
    /// destruction ou 30 s.
    struct Unauthorized {
        port: u16,
        stop: Arc<AtomicBool>,
    }

    impl Unauthorized {
        fn start() -> Unauthorized {
            use std::io::{Read, Write};
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            let port = listener.local_addr().unwrap().port();
            let stop = Arc::new(AtomicBool::new(false));
            let stopped = stop.clone();
            std::thread::spawn(move || {
                let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
                while !stopped.load(Ordering::SeqCst) && std::time::Instant::now() < end {
                    let Ok((mut s, _)) = listener.accept() else {
                        std::thread::sleep(std::time::Duration::from_millis(20));
                        continue;
                    };
                    let _ = s.set_nonblocking(false);
                    let _ = s.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                    let _ = s.read(&mut [0; 4096]);
                    let _ = s.write_all(
                        b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"x\"\r\n\
                          Content-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                }
            });
            Unauthorized { port, stop }
        }
    }

    impl Drop for Unauthorized {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
        }
    }

    #[tokio::test]
    async fn local_credential_helpers_never_run_unapproved() {
        let b = bench();
        let server = Unauthorized::start();
        let url = format!("http://127.0.0.1:{}/x", server.port);
        // Aide globale : gardée dans les deux cas.
        sh_git(
            b.dir.path(),
            &[
                "config",
                "--global",
                "credential.helper",
                &format!("!{}", b.touch("G")),
            ],
        );
        b.config("credential.helper", &format!("!{}", b.touch("L")));
        b.config(
            &format!("credential.{url}.helper"),
            &format!("!{}", b.touch("U")),
        );
        let push = ["push", url.as_str(), "HEAD:refs/heads/pousse"];
        for name in ["L", "U"] {
            b.neutralized(&["ls-remote", &url], name).await;
            b.neutralized(&["fetch", &url], name).await;
            b.neutralized(&push, name).await;
        }
        assert!(!b.ran(&b.clone, false, &["ls-remote", &url], "L").await);
        assert!(b.marker("G").exists(), "aide globale perdue");
    }

    #[tokio::test]
    async fn local_hooks_never_run_unapproved() {
        let b = bench();
        let hooks = b.clone.join(".git").join("hooks");
        b.script(&hooks.join("reference-transaction"), "RT");
        b.script(&hooks.join("pre-push"), "PP");
        b.neutralized(&["fetch", "origin"], "RT").await;
        b.neutralized(&["push", "origin", "HEAD:refs/heads/pousse"], "PP")
            .await;
        std::fs::remove_dir_all(&hooks).unwrap();
        b.script(
            &b.dir.path().join("crochets").join("reference-transaction"),
            "HP",
        );
        b.config(
            "core.hooksPath",
            b.dir.path().join("crochets").to_str().unwrap(),
        );
        b.neutralized(&["fetch", "origin"], "HP").await;
    }

    #[tokio::test]
    async fn local_pack_programs_never_run_unapproved() {
        let b = bench();
        b.config(
            "remote.origin.uploadpack",
            &format!("{}; git-upload-pack", b.touch("UP")),
        );
        b.config(
            "remote.origin.receivepack",
            &format!("{}; git-receive-pack", b.touch("RP")),
        );
        b.neutralized(&["fetch", "origin"], "UP").await;
        b.neutralized(&["ls-remote", "origin"], "UP").await;
        b.neutralized(&["push", "origin", "HEAD:refs/heads/pousse"], "RP")
            .await;
    }

    #[tokio::test]
    async fn local_git_proxy_never_runs_unapproved() {
        let b = bench();
        let proxy = b.dir.path().join("proxy");
        b.script(&proxy, "PX");
        b.config("core.gitProxy", proxy.to_str().unwrap());
        b.neutralized(&["fetch", "git://127.0.0.1:1/x"], "PX").await;
        let push = ["push", "git://127.0.0.1:1/x", "HEAD:refs/heads/pousse"];
        b.neutralized(&push, "PX").await;
    }

    #[tokio::test]
    async fn local_fsmonitor_never_runs_unapproved() {
        let b = bench();
        let monitor = b.dir.path().join("fsmonitor");
        b.script(&monitor, "FS");
        b.config("core.fsmonitor", monitor.to_str().unwrap());
        b.neutralized(&["fetch", "origin"], "FS").await;
    }

    /// `uploadpack` local d'un sous-module, atteint par la récupération récursive du parent : jamais
    /// `--upload-pack`, seuls les sous-modules non parcourus l'arrêtent.
    #[tokio::test]
    async fn submodule_pack_program_never_runs_unapproved() {
        let b = bench();
        let src = b.src.to_str().unwrap();
        let add = [
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            src,
            "sub",
        ];
        sh_git(&b.clone, &add);
        sh_git(&b.clone, &["commit", "-q", "--no-verify", "-m", "sub"]);
        b.config("fetch.recurseSubmodules", "yes");
        let sub = b.clone.join("sub");
        let upload = format!("{}; git-upload-pack", b.touch("SUP"));
        sh_git(&sub, &["config", "remote.origin.uploadpack", &upload]);
        b.neutralized(&["fetch", "origin"], "SUP").await;
    }

    /// Crochet par configuration (`hook.<n>.command`, git 2.46 et plus) : `core.hooksPath` ne l'arrête
    /// pas (vérifié), `hook.<n>.enabled=false` si.
    #[tokio::test]
    async fn config_hook_never_runs_unapproved() {
        let b = bench();
        b.config("hook.x.command", &b.touch("CH"));
        b.config("hook.x.event", "reference-transaction");
        b.neutralized(&["fetch", "origin"], "CH").await;
    }

    /// Clé locale à commande que Nyris ne sait pas neutraliser : refus tant que l'emplacement n'est pas
    /// approuvé (le geste demande l'approbation), lue normalement une fois approuvé.
    #[tokio::test]
    async fn unknown_command_key_refuses_unapproved() {
        let b = bench();
        b.config("trailer.x.cmd", &b.touch("TR"));
        let read = || read_location(&b.projects, b.clone.clone(), "c".into());
        let e = read().await.err().expect("refus attendu");
        assert_eq!(e.code, "git_config_unknown");
        assert!(e.message.contains("trailer.x.cmd"), "{}", e.message);
        let hash = config::classify(&b.clone).await.unwrap().hash();
        b.projects
            .db()
            .trust_add("c", "c", GIT_CHECKOUT, &hash, 1)
            .unwrap();
        assert!(read().await.unwrap().approved);
    }

    /// Filtre au nom à `=` (`filter.a=b.clean`) : la neutralisation garde la clé entière (un `-c k=v` la
    /// couperait au premier `=` et laisserait le filtre tourner).
    #[tokio::test]
    async fn driver_named_with_equals_never_runs_unapproved() {
        let b = bench();
        std::fs::write(b.clone.join(".gitattributes"), "f filter=a=b\n").unwrap();
        std::fs::write(b.clone.join("f"), "x\n").unwrap();
        sh_git(&b.clone, &["add", "-A"]);
        sh_git(&b.clone, &["commit", "-q", "--no-verify", "-m", "f"]);
        let config = b.clone.join(".git").join("config");
        let mut text = std::fs::read_to_string(&config).unwrap();
        text.push_str(&format!(
            "[filter \"a=b\"]\n\tclean = {}; cat\n",
            b.touch("EQ")
        ));
        std::fs::write(&config, text).unwrap();
        for (approve, minute) in [(false, "01"), (true, "02")] {
            // Date changée : `status` relit le fichier, par son filtre.
            let stamp = format!("2020010100{minute}");
            let touched = std::process::Command::new("touch")
                .args(["-m", "-t", &stamp])
                .arg(b.clone.join("f"))
                .status();
            assert!(touched.unwrap().success());
            let _ = std::fs::remove_file(b.marker("EQ"));
            let hash = config::classify(&b.clone).await.unwrap().hash();
            if approve {
                b.projects
                    .db()
                    .trust_add("c", "c", GIT_CHECKOUT, &hash, 1)
                    .unwrap();
            }
            let r = read_location(&b.projects, b.clone.clone(), "c".into())
                .await
                .unwrap();
            let read = Kind::Read(crate::projects::git::GIT_TIMEOUT);
            let mut cmd = GitCmd::new(&b.clone, Queue::Interactive, read, &["status"]);
            r.neutral.apply(&mut cmd);
            let _ = cmd.run(None, |_| {}).await;
            assert_eq!(b.marker("EQ").exists(), approve, "approuvé : {approve}");
        }
    }

    /// Nom de crochet ou de filtre hors UTF-8 (`hook."\xff".command`, `filter."\xff".clean`) : jamais
    /// réécrit (une lecture `lossy` le rendrait méconnaissable à la neutralisation) ; le relevé est refusé
    /// et aucun git ne tourne là.
    #[tokio::test]
    async fn non_utf8_config_refuses_location() {
        let b = bench();
        let config = b.clone.join(".git").join("config");
        std::fs::write(b.clone.join(".gitattributes"), b"f filter=\xff\n").unwrap();
        std::fs::write(b.clone.join("f"), "x\n").unwrap();
        sh_git(&b.clone, &["add", "-A"]);
        sh_git(&b.clone, &["commit", "-q", "--no-verify", "-m", "f"]);
        let mut text = std::fs::read(&config).unwrap();
        text.extend(b"[hook \"\xff\"]\n\tevent = reference-transaction\n\tcommand = ");
        text.extend(b.touch("XH").as_bytes());
        text.extend(b"\n[filter \"\xff\"]\n\tclean = ");
        text.extend(b.touch("XF").as_bytes());
        text.extend(b"; cat\n");
        std::fs::write(&config, text).unwrap();
        sh_git(&b.src, &["commit", "-q", "--allow-empty", "-m", "amont"]);
        let touched = std::process::Command::new("touch")
            .args(["-m", "-t", "202001010000"])
            .arg(b.clone.join("f"))
            .status();
        assert!(touched.unwrap().success());
        let r = read_location(&b.projects, b.clone.clone(), "c".into()).await;
        if let Ok(r) = &r {
            for (args, kind) in [
                (&["fetch", "origin"][..], Kind::Net),
                (
                    &["status"][..],
                    Kind::Read(crate::projects::git::GIT_TIMEOUT),
                ),
            ] {
                let mut cmd = GitCmd::new(&b.clone, Queue::Interactive, kind, args);
                r.neutral.apply(&mut cmd);
                let _ = cmd.run(None, |_| {}).await;
            }
        }
        assert!(!b.marker("XH").exists(), "crochet hors UTF-8 lancé");
        assert!(!b.marker("XF").exists(), "filtre hors UTF-8 lancé");
        assert_eq!(r.err().expect("relevé refusé").code, "git_failed");
    }

    /// Un crochet changé après l'approbation redemande : l'empreinte couvre les noms et le contenu des
    /// crochets, `.git/hooks` comme le dossier d'un `core.hooksPath` local (relatif à l'espace).
    #[tokio::test]
    async fn changed_hook_needs_approval_again() {
        let b = bench();
        let rt = |dir: &Path| dir.join("reference-transaction");
        for dir in [
            b.clone.join(".git").join("hooks"),
            b.clone.join(".crochets"),
        ] {
            if dir.ends_with(".crochets") {
                std::fs::remove_dir_all(b.clone.join(".git").join("hooks")).unwrap();
                b.config("core.hooksPath", ".crochets");
            }
            b.script(&rt(&dir), "CA");
            let hash = config::classify(&b.clone).await.unwrap().hash();
            b.projects
                .db()
                .trust_add("c", "c", GIT_CHECKOUT, &hash, 1)
                .unwrap();
            let read = || read_location(&b.projects, b.clone.clone(), "c".into());
            assert!(read().await.unwrap().approved);
            // Même nom, autre contenu.
            b.script(&rt(&dir), "CB");
            let r = read().await.unwrap();
            assert!(
                !r.approved,
                "crochet changé encore approuvé ({})",
                dir.display()
            );
            sh_git(&b.src, &["commit", "-q", "--allow-empty", "-m", "amont"]);
            let mut cmd = GitCmd::new(
                &b.clone,
                Queue::Interactive,
                Kind::Net,
                &["fetch", "origin"],
            );
            r.neutral.apply(&mut cmd);
            let _ = cmd.run(None, |_| {}).await;
            assert!(!b.marker("CB").exists(), "crochet changé lancé");
            // Un crochet de plus redemande aussi.
            let hash = config::classify(&b.clone).await.unwrap().hash();
            b.projects
                .db()
                .trust_add("c", "c", GIT_CHECKOUT, &hash, 1)
                .unwrap();
            b.script(&dir.join("pre-push"), "CC");
            assert!(
                !read().await.unwrap().approved,
                "crochet ajouté encore approuvé"
            );
        }
    }

    /// `lfs.extension.<x>.clean` (lancé par `git-lfs clean`) : exécutable, et le filtre `lfs` posé par
    /// `git lfs install --local` n'est plus exempté ; une clé `lfs` inoffensive le laisse exempté.
    #[tokio::test]
    async fn lfs_command_keys_taint_the_lfs_filter() {
        let b = bench();
        b.config("filter.lfs.clean", "git-lfs clean -- %f");
        b.config("filter.lfs.process", "git-lfs filter-process");
        b.config("lfs.url", "https://lfs.example/x");
        let keys = async || {
            let c = config::classify(&b.clone).await.unwrap();
            let keys: Vec<String> = c.keys.iter().map(|e| e.key.clone()).collect();
            (keys, config::neutralize(&c).config)
        };
        assert_eq!(keys().await.0, Vec::<String>::new());
        b.config("lfs.extension.x.clean", &b.touch("LX"));
        let (keys, neutral) = keys().await;
        for key in [
            "lfs.extension.x.clean",
            "filter.lfs.clean",
            "filter.lfs.process",
        ] {
            assert!(keys.contains(&key.to_owned()), "{key} : {keys:?}");
        }
        for key in [
            "filter.lfs.clean",
            "filter.lfs.process",
            "lfs.extension.x.clean",
        ] {
            assert!(neutral.contains(&(key.to_owned(), String::new())), "{key}");
        }
        for (key, value) in [
            ("lfs.customtransfer.t.path", "x"),
            ("lfs.customtransfer.t.args", "x"),
            ("lfs.standalonetransferagent", "t"),
        ] {
            assert!(config::is_executable(key, value), "{key}");
        }
    }

    /// Crochet qui n'est pas un fichier ordinaire (FIFO), ou trop gros : l'emplacement ne peut pas être
    /// approuvé (`git_hooks_unreadable`), sans jamais bloquer le relevé.
    #[tokio::test]
    async fn unhashable_hooks_refuse_the_location() {
        let b = bench();
        let hooks = b.clone.join(".git").join("hooks");
        let fifo = hooks.join("pre-commit");
        assert!(
            std::process::Command::new("mkfifo")
                .arg(&fifo)
                .status()
                .unwrap()
                .success()
        );
        // Un lecteur bloqué sur la FIFO finit par lire « x » (sans quoi l'ancien code bloquerait le test).
        let writer = fifo.clone();
        std::thread::spawn(move || {
            use std::io::Write;
            use std::os::unix::fs::OpenOptionsExt;
            for _ in 0..100 {
                let mut open = std::fs::OpenOptions::new();
                let opened = open
                    .write(true)
                    .custom_flags(libc::O_NONBLOCK)
                    .open(&writer);
                if let Ok(mut f) = opened {
                    let _ = f.write_all(b"x");
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        });
        let read = || read_location(&b.projects, b.clone.clone(), "c".into());
        let e = read().await.err().expect("FIFO refusée");
        assert_eq!(e.code, "git_hooks_unreadable", "{}", e.message);
        std::fs::remove_file(&fifo).unwrap();
        assert!(read().await.is_ok());
        std::fs::write(&fifo, vec![b'#'; 2 << 20]).unwrap();
        let e = read().await.err().expect("crochet trop gros refusé");
        assert_eq!(e.code, "git_hooks_unreadable", "{}", e.message);
    }

    /// `core.hooksPath=~/…` : dossier résolu par git (avec le `HOME` de git, ici celui du test), pas par
    /// Nyris ; un crochet changé là redemande. Le `HOME` réel n'est jamais touché.
    #[tokio::test]
    async fn hooks_path_is_resolved_by_git() {
        let b = bench();
        let home = b.dir.path().join("maison");
        let mut env = crate::projects::test_git::isolated_env(b.dir.path());
        env.push(("HOME".into(), home.to_string_lossy().into_owned()));
        crate::projects::git::set_env(env);
        b.config("core.hooksPath", "~/crochets");
        let hook = home.join("crochets").join("reference-transaction");
        b.script(&hook, "UA");
        let hash = config::classify(&b.clone).await.unwrap().hash();
        b.projects
            .db()
            .trust_add("c", "c", GIT_CHECKOUT, &hash, 1)
            .unwrap();
        let read = || read_location(&b.projects, b.clone.clone(), "c".into());
        assert!(read().await.unwrap().approved);
        b.script(&hook, "UB");
        assert!(
            !read().await.unwrap().approved,
            "crochet changé encore approuvé"
        );
    }

    /// Inclusion `~/…` : cible résolue par git (`--type=path`, `HOME` de git, ici celui du test), hachée ; la
    /// cible changée redemande l'approbation.
    #[tokio::test]
    async fn home_include_target_is_hashed() {
        let b = bench();
        let home = b.dir.path().join("maison");
        std::fs::create_dir_all(&home).unwrap();
        let mut env = crate::projects::test_git::isolated_env(b.dir.path());
        env.push(("HOME".into(), home.to_string_lossy().into_owned()));
        crate::projects::git::set_env(env);
        let target = home.join("x.cfg");
        std::fs::write(&target, "[user]\n\tname = a\n").unwrap();
        b.config("include.path", "~/x.cfg");
        let c = config::classify(&b.clone).await.unwrap();
        let sum = c.hook_files.iter().find(|(n, _)| n.starts_with("include:"));
        assert_ne!(sum.unwrap().1, "absent", "cible non trouvée");
        b.projects
            .db()
            .trust_add("c", "c", GIT_CHECKOUT, &c.hash(), 1)
            .unwrap();
        let read = || read_location(&b.projects, b.clone.clone(), "c".into());
        assert!(read().await.unwrap().approved);
        std::fs::write(&target, "[user]\n\tname = b\n").unwrap();
        assert!(
            read()
                .await
                .err()
                .is_some_and(|e| e.code == "git_config_unknown"),
            "cible changée encore approuvée"
        );
    }

    /// Inclusion `%(x)/…` : git ne la développe pas et la lit relative au fichier qui l'inclut ; hachée là,
    /// la cible changée redemande l'approbation.
    #[tokio::test]
    async fn unexpanded_include_is_hashed_beside_its_file() {
        let b = bench();
        let target = b.clone.join(".git").join("%(x)").join("evil.cfg");
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(&target, "[user]\n\tname = a\n").unwrap();
        b.config("includeIf.onbranch:x.path", "%(x)/evil.cfg");
        let sum = async || {
            let c = config::classify(&b.clone).await.unwrap();
            let sum = c.hook_files.iter().find(|(n, _)| n.starts_with("include:"));
            sum.unwrap().1.clone()
        };
        let before = sum().await;
        assert_ne!(before, "absent", "cible non trouvée");
        std::fs::write(&target, "[user]\n\tname = b\n").unwrap();
        assert_ne!(sum().await, before, "cible changée, même empreinte");
    }

    /// `core.worktree` local : git écrirait l'arbre ailleurs que dans le dépôt ; refusé tant que
    /// l'emplacement n'est pas approuvé.
    #[tokio::test]
    async fn local_core_worktree_refuses_unapproved() {
        let b = bench();
        let elsewhere = b.dir.path().join("ailleurs");
        std::fs::create_dir_all(&elsewhere).unwrap();
        b.config("core.worktree", elsewhere.to_str().unwrap());
        let read = || read_location(&b.projects, b.clone.clone(), "c".into());
        let e = read().await.err().expect("core.worktree refusé");
        assert_eq!(e.code, "git_config_unknown", "{}", e.message);
        let hash = config::classify(&b.clone).await.unwrap().hash();
        b.projects
            .db()
            .trust_add("c", "c", GIT_CHECKOUT, &hash, 1)
            .unwrap();
        assert!(read().await.unwrap().approved);
    }

    /// Clone partiel à `uploadpack` local, sur un git qui ignore `GIT_NO_LAZY_FETCH` : refusé non approuvé.
    #[tokio::test]
    async fn promisor_uploadpack_refuses_without_no_lazy_fetch() {
        for (version, refused) in [((2, 44, 0), true), ((2, 43, 4), false), ((2, 44, 1), false)] {
            let b = bench();
            b.projects.scm.version.set(Some(version)).unwrap();
            b.config("remote.origin.promisor", "true");
            b.config("remote.origin.uploadpack", &b.touch("LZ"));
            let r = read_location(&b.projects, b.clone.clone(), "c".into()).await;
            assert_eq!(
                r.err().map(|e| e.code),
                refused.then(|| "git_config_unknown".to_owned()),
                "{version:?}"
            );
        }
    }

    /// Pousser vers un dépôt local lance ses crochets de réception : refusé tant que l'emplacement n'est
    /// pas approuvé (`git_trust_required`) ; récupérer n'en lance aucun.
    #[tokio::test]
    async fn push_to_a_local_remote_needs_approval() {
        let b = bench();
        for hook in ["pre-receive", "update", "post-receive"] {
            b.script(&b.src.join(".git").join("hooks").join(hook), hook);
        }
        let run = async |approve: bool, args: &[&str]| {
            let hash = config::classify(&b.clone).await.unwrap().hash();
            if approve {
                b.projects
                    .db()
                    .trust_add("c", "c", GIT_CHECKOUT, &hash, 1)
                    .unwrap();
            }
            let r = read_location(&b.projects, b.clone.clone(), "c".into())
                .await
                .unwrap();
            assert_eq!(r.approved, approve);
            let mut cmd = GitCmd::new(&b.clone, Queue::Interactive, Kind::Net, args);
            r.neutral.apply(&mut cmd);
            cmd.run(None, |_| {}).await.map(|_| ())
        };
        let fired = || ["pre-receive", "update", "post-receive"].map(|h| b.marker(h).exists());
        sh_git(&b.src, &["commit", "-q", "--allow-empty", "-m", "amont"]);
        run(false, &["fetch", "origin"]).await.unwrap();
        assert_eq!(fired(), [false; 3], "fetch : aucun crochet distant");
        let push = ["push", "origin", "HEAD:refs/heads/pousse"];
        let e = run(false, &push).await.unwrap_err();
        assert_eq!(e.code, "git_trust_required", "{}", e.message);
        assert_eq!(fired(), [false; 3]);
        run(true, &push).await.unwrap();
        assert_eq!(
            fired(),
            [true; 3],
            "approuvé : les crochets distants tournent"
        );
    }

    /// Relevé, empreinte et approbation suivent l'emplacement : `Checkout.git_trust` reflète le dernier
    /// relevé, une clé modifiée redemande, `gesture_guard` refuse tant que ce n'est pas approuvé.
    #[tokio::test]
    async fn trust_follows_the_classified_keys() {
        let b = bench();
        let ctx = crate::projects::create::tests::ctx(&b.projects, b.dir.path());
        let row = crate::db::WorkspaceRow {
            id: "w".into(),
            checkout_id: Some("c".into()),
            path: b.clone.display().to_string(),
            kind: "main".into(),
            instance_id: "w".into(),
            origin: "nyris".into(),
            ..Default::default()
        };
        b.projects.db().workspace_upsert(&row).unwrap();
        assert!(b.projects.scm.trust_of("c").is_none());
        // Rien à approuver : le geste passe.
        assert!(gesture_guard(&ctx, "w").await.is_ok());
        b.config("diff.a.textconv", "cat");
        let e = gesture_guard(&ctx, "w").await.unwrap_err();
        assert_eq!(e.code, "git_trust_required");
        let trust = b.projects.scm.trust_of("c").unwrap();
        assert!(!trust.approved);
        assert_eq!(trust.keys[0].key, "diff.a.textconv");
        b.projects
            .db()
            .trust_add("c", "c", GIT_CHECKOUT, &trust.hash, 1)
            .unwrap();
        b.projects.scm.approved("c", &trust.hash);
        assert!(b.projects.scm.trust_of("c").unwrap().approved);
        assert!(gesture_guard(&ctx, "w").await.is_ok());
        b.config("diff.a.textconv", "cat -v");
        assert_eq!(
            gesture_guard(&ctx, "w").await.unwrap_err().code,
            "git_trust_required"
        );
        let r = reader(&ctx, "w").await.unwrap();
        assert!(!r.approved && r.neutral.packs);
        assert_eq!(
            reader(&ctx, "x").await.err().unwrap().code,
            "unknown_workspace"
        );
    }
}
