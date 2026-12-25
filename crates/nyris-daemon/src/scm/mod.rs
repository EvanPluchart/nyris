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
use std::path::PathBuf;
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
pub(crate) async fn reader(ctx: &OpCtx, workspace_id: &str) -> Result<Reader, v1::Error> {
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
    read_location(&ctx.projects, path, checkout_id).await
}

/// `Reader` de `path`, espace du checkout `checkout_id` (sans contrôle de version : la création d'un
/// espace, en J3, s'en sert aussi). Le relevé met à jour `Checkout.git_trust`.
pub(crate) async fn read_location(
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
    let r = reader(ctx, workspace_id).await?;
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
        for name in ["L", "U"] {
            b.neutralized(&["ls-remote", &url], name).await;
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
