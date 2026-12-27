//! Exécuteur de `gh` et `glab`, **jamais tués** (`detached::run_detached`) : créneaux (4, à part des 3 de
//! git réseau), dossier courant neutre, environnement maîtrisé, corps par stdin, sortie bornée, réessais des
//! lectures, budget et disjoncteur par hôte (`budget.rs`).
//!
//! La sortie et l'environnement de `gh` / `glab` ne sont pas fiables : stderr passe par `redact` avant toute
//! erreur, aucun en-tête brut ni corps ne va dans `tracing`, seuls quelques en-têtes sont gardés. Hôte et
//! dépôt viennent de `remote.<n>.url`, que le dépôt écrit : validés, puis passés en `--flag=valeur`.
//!
//! Créneaux d'après Orca (MIT), `github-operation-slots.ts` (4 appels à la fois, globaux) ; réessais et
//! disjoncteur, `gh-retry-policy.ts` et `gh-rate-limit-breaker.ts`. Code écrit pour Nyris.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use nyris_protocol::v1;
use regex::Regex;
use tokio::sync::{Notify, Semaphore};

use super::budget::{Bucket, Budget, Etags};
use super::detect::Hosts;
use super::poll::RepoKey;
use crate::db::now_ms;
use crate::detached::{Capture, RunError, run_detached};
use crate::projects::err;
use crate::projects::git::clear_net_logs;
use crate::projects::redact::redact;
use crate::scm::admission::ADMISSION_WAIT;
use crate::terminals::Terminals;
use crate::terminals::shell::find_executable;

/// Appels de `gh` / `glab` en cours, tous hôtes confondus.
const SLOTS: usize = 4;
/// Échéance d'un appel : au-delà, il est abandonné (le processus finit seul, son créneau reste pris).
const CALL_DEADLINE: Duration = Duration::from_secs(30);
/// stdout gardé d'un appel (une lecture d'API), sous `MAX_FRAME_LEN` ; au-delà, `too_large`.
pub(crate) const STDOUT_MAX: u64 = 8 * 1024 * 1024;
/// Journal de CI sur le disque : au-delà, le téléchargement est abandonné (`too_large`).
pub(crate) const LOG_DISK_MAX: u64 = 64 * 1024 * 1024;
/// Fin de journal relue (le cœur détaché en rend un octet de plus : le début manque).
pub(crate) const LOG_KEEP: u64 = 256 * 1024;
/// En-têtes lus au plus dans une sortie `--include`.
const HEADERS_MAX: usize = 64 * 1024;
/// Attentes avant chaque réessai d'une lecture (erreur réseau, 5xx).
const RETRIES: [Duration; 2] = [Duration::from_millis(250), Duration::from_secs(1)];
/// `Retry-After` plus long : pas de réessai, le seau part au disjoncteur.
const RETRY_AFTER_MAX: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cli {
    Gh,
    Glab,
}

impl Cli {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Cli::Gh => "gh",
            Cli::Glab => "glab",
        }
    }
}

/// Le programme `cli` : cherché dans le `PATH` de l'environnement de connexion (Homebrew hors du `PATH` de
/// launchd), puis dans celui du démon.
pub(crate) async fn locate(cli: Cli, terminals: &Terminals) -> Option<PathBuf> {
    locate_named(cli.name(), terminals).await
}

/// `locate` d'un programme nommé (`ssh`).
pub(crate) async fn locate_named(name: &str, terminals: &Terminals) -> Option<PathBuf> {
    let login = terminals.login_path().await;
    let daemon = std::env::var("PATH").ok();
    locate_in(name, login.as_deref(), daemon.as_deref())
}

fn locate_in(name: &str, login: Option<&str>, daemon: Option<&str>) -> Option<PathBuf> {
    let pathext = std::env::var("PATHEXT").ok();
    [login, daemon]
        .into_iter()
        .flatten()
        .find_map(|path| find_executable(name, Some(path), pathext.as_deref()))
}

/// Un appel. `args` commence par la sous-commande (`api`, `pr`…) ; `--hostname=` (`api`) ou `--repo=` est
/// ajouté par `run`. `stdin` : le corps (`--input -`, `-F body=@-`), jamais sur la ligne de commande.
/// `host` vide : appel sans hôte (`auth status`, `--version`), argv constant, hors budget.
#[derive(Debug, Clone)]
pub(crate) struct ForgeCall {
    pub cli: Cli,
    /// Rendu par `locate`.
    pub bin: PathBuf,
    pub host: String,
    /// `<propriétaire>/<dépôt>` (`gh`) ou `<groupe>[/<sous-groupe>…]/<projet>` (`glab`) ; exigé hors `api`.
    pub repo: Option<String>,
    pub args: Vec<OsString>,
    pub stdin: Option<Vec<u8>>,
    /// Geste de l'utilisateur : passe les planchers du budget.
    pub gesture: bool,
    pub bucket: Bucket,
    /// Lecture ou écriture, dit par l'appelant : seule une lecture est réessayée (`retryable`).
    pub intent: Intent,
    /// `--include` ajouté par l'exécuteur : ligne d'état et en-têtes lus en tête de stdout. Sans lui, stdout
    /// est un corps, même s'il commence par `HTTP/`.
    pub include: bool,
    /// stdout est un journal : `LOG_DISK_MAX` sur le disque, seule sa fin relue (`Capture::Tail`).
    pub log: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Intent {
    Read,
    Write,
}

/// Sortie d'un appel réussi : ligne d'état et en-têtes gardés d'une sortie `--include` (sinon 0 et rien),
/// corps (vide pour un 304 : celui du cache vaut).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CliOutput {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// Créneaux, dossiers et budgets des appels.
pub(crate) struct Forge {
    slots: Arc<Semaphore>,
    /// `<données>/forge` : `cwd` (vide, dossier courant de chaque appel) et `out` (sorties).
    dir: PathBuf,
    budgets: Mutex<HashMap<String, Budget>>,
    /// Hôtes connus de `gh` et `glab`, alias SSH, versions (`detect.rs`).
    hosts: Mutex<Hosts>,
    /// Réponses à ETag des lectures de la cadence (`If-None-Match`).
    etags: Mutex<Etags>,
    /// Relectures demandées à la cadence (`refresh_project`, `after_push`).
    requests: Mutex<Requests>,
    /// Fils lus par la page de chaque PR : `(hôte, dépôt en minuscules, numéro)` → identifiants. Une
    /// réponse ou une résolution ne vise qu'un fil de cette liste.
    threads: Mutex<HashMap<(String, String, u32), HashSet<String>>>,
    /// Réveille la cadence : une demande est arrivée.
    pub(crate) wake: Notify,
    /// Avance de l'horloge (tests : l'horloge du test, budgets et cadence compris).
    skew: AtomicI64,
    /// Environnement hérité ajouté (tests : variables à retirer ; `FAKE_FORGE_DIR` ne passe pas, le faux
    /// trouve son état à côté de son dossier).
    #[cfg(test)]
    pub(crate) env: Vec<(String, String)>,
}

/// Relectures demandées à la cadence, prises à son tour suivant.
#[derive(Debug, Default)]
pub(crate) struct Requests {
    /// Projets à relire aussitôt (`ForgeRefresh`, J5e) : passe l'attente, jamais le disjoncteur.
    pub projects: HashSet<String>,
    /// Projets à relire bientôt, en lecture de fond (aperçu du nettoyage) : sous le plafond et les planchers.
    pub soon: HashSet<String>,
    /// Poussées réussies : (projet, instant en ms).
    pub pushed: Vec<(String, i64)>,
}

static FORGE: OnceLock<Forge> = OnceLock::new();

/// Pose `<données>/forge` au démarrage du démon et efface les sorties qu'un démon précédent y a laissées.
pub(crate) fn init(data_dir: &Path) {
    let dir = data_dir.join("forge");
    clear_net_logs(&dir.join("out"));
    if FORGE.set(Forge::new(dir)).is_err() {
        tracing::warn!("exécuteur des hébergeurs déjà posé");
    }
}

/// L'exécuteur du démon (posé par `init`).
pub(crate) fn forge() -> &'static Forge {
    FORGE.get_or_init(|| Forge::new(std::env::temp_dir().join("nyris-forge")))
}

/// Un appel, par l'exécuteur du démon.
pub(crate) async fn run(call: ForgeCall) -> Result<CliOutput, v1::Error> {
    forge().run(call).await
}

impl Forge {
    fn new(dir: PathBuf) -> Forge {
        Forge {
            slots: Arc::new(Semaphore::new(SLOTS)),
            dir,
            budgets: Mutex::default(),
            hosts: Mutex::default(),
            etags: Mutex::default(),
            requests: Mutex::default(),
            threads: Mutex::default(),
            wake: Notify::new(),
            skew: AtomicI64::new(0),
            #[cfg(test)]
            env: Vec::new(),
        }
    }

    /// Heure de l'exécuteur, en ms depuis l'époque (budgets, disjoncteur, recul, cadence).
    pub(crate) fn now(&self) -> i64 {
        now_ms().saturating_add(self.skew.load(Ordering::Relaxed))
    }

    /// Tests : avance l'horloge de l'exécuteur de `ms`.
    #[cfg(test)]
    pub(crate) fn advance(&self, ms: i64) {
        self.skew.fetch_add(ms, Ordering::Relaxed);
    }

    /// Réponses à ETag. Jamais tenu à travers un `await`.
    pub(crate) fn etags(&self) -> MutexGuard<'_, Etags> {
        self.etags.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Relit le projet `project_id` aussitôt, **sans attendre** : la demande est posée, la cadence réveillée,
    /// la lecture se fait dans sa tâche (hors de `mutates()`). Passe l'intervalle, le répit, le plafond et le
    /// recul hors ligne ; jamais le disjoncteur. Point d'entrée de J5e (nettoyage) : un état inconnu ou
    /// `stale` n'est jamais « fusionné ».
    pub(crate) fn refresh_project(&self, project_id: &str) {
        self.requests().projects.insert(project_id.to_owned());
        self.wake.notify_one();
    }

    /// Le dépôt du projet relu dès que le répit et le plafond le permettent, jamais en geste.
    pub(crate) fn refresh_soon(&self, project_id: &str) {
        self.requests().soon.insert(project_id.to_owned());
        self.wake.notify_one();
    }

    /// Poussée réussie dans le projet `project_id` : son dépôt est relu 2,5 s après.
    pub(crate) fn after_push(&self, project_id: &str, now: i64) {
        self.requests().pushed.push((project_id.to_owned(), now));
        self.wake.notify_one();
    }

    /// Tests : relecture de fond du projet demandée et pas encore prise.
    #[cfg(test)]
    pub(crate) fn peek_soon(&self, project_id: &str) -> bool {
        self.requests().soon.contains(project_id)
    }

    /// Tests : relecture du projet demandée et pas encore prise.
    #[cfg(test)]
    pub(crate) fn peek_refresh(&self, project_id: &str) -> bool {
        self.requests().projects.contains(project_id)
    }

    /// Fils lus à l'instant par la page de la PR `number` de `key` (remplacent les précédents).
    pub(crate) fn threads_fetched(&self, key: &RepoKey, number: u32, ids: Vec<String>) {
        let mut threads = self.threads.lock().unwrap_or_else(|e| e.into_inner());
        // ponytail: tout oublié au-delà de 64 PR ; une page rouverte relit ses fils.
        if threads.len() >= 64 {
            threads.clear();
        }
        let k = (
            key.host.to_ascii_lowercase(),
            key.repo.to_ascii_lowercase(),
            number,
        );
        threads.insert(k, ids.into_iter().collect());
    }

    /// `id` est un fil lu par la page de la PR `number` de `key`.
    pub(crate) fn thread_known(&self, key: &RepoKey, number: u32, id: &str) -> bool {
        let threads = self.threads.lock().unwrap_or_else(|e| e.into_inner());
        let k = (
            key.host.to_ascii_lowercase(),
            key.repo.to_ascii_lowercase(),
            number,
        );
        threads.get(&k).is_some_and(|ids| ids.contains(id))
    }

    /// Demandes en attente, vidées.
    pub(crate) fn take_requests(&self) -> Requests {
        std::mem::take(&mut *self.requests())
    }

    fn requests(&self) -> MutexGuard<'_, Requests> {
        self.requests.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `f` sur le budget de `host` (en minuscules, comme `run`).
    pub(crate) fn budget<T>(&self, host: &str, f: impl FnOnce(&mut Budget) -> T) -> T {
        let mut budgets = self.budgets.lock().unwrap_or_else(|e| e.into_inner());
        f(budgets.entry(host.to_ascii_lowercase()).or_default())
    }

    /// Hôtes connus, alias, versions. Jamais tenu à travers un `await`.
    pub(crate) fn hosts(&self) -> MutexGuard<'_, Hosts> {
        self.hosts.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Dossier courant neutre des appels (et de `ssh -G`), créé au besoin.
    pub(crate) fn cwd(&self) -> std::io::Result<PathBuf> {
        let cwd = self.dir.join("cwd");
        crate::private::dir(&cwd)?;
        Ok(cwd)
    }

    pub(crate) async fn run(&self, mut call: ForgeCall) -> Result<CliOutput, v1::Error> {
        // Un seul budget par hôte, quelle que soit la casse de l'URL du distant.
        call.host.make_ascii_lowercase();
        let args = argv(&call)?;
        let read = retryable(&call);
        let mut delays = RETRIES.iter();
        loop {
            let now = self.now();
            self.budget(&call.host, |b| b.allow(call.bucket, call.gesture, now))?;
            let failed = match self.once(&call, &args).await {
                Ok(out) => {
                    let now = self.now();
                    self.budget(&call.host, |b| {
                        // Un 304 ne coûte rien ; les en-têtes, s'il y en a, ont le dernier mot.
                        if out.status != 304 {
                            b.debit(call.bucket);
                        }
                        match call.cli {
                            Cli::Glab => b.update_gitlab(&out.headers, now),
                            Cli::Gh => b.update_github_headers(&out.headers, now),
                        }
                        b.online();
                    });
                    return Ok(out);
                }
                Err(failed) => failed,
            };
            self.budget(&call.host, |b| b.debit(call.bucket));
            let limited = failed.error.code == "forge_rate_limited";
            let delay = match failed.retry_after {
                Some(wait) if limited && wait <= RETRY_AFTER_MAX => delays.next().map(|_| wait),
                _ if failed.transient => delays.next().copied(),
                _ => None,
            };
            match delay.filter(|_| read) {
                Some(delay) => tokio::time::sleep(delay).await,
                None => {
                    let now = self.now();
                    if limited {
                        self.budget(&call.host, |b| b.trip(call.bucket, now));
                    }
                    // Erreur réseau (pas un créneau plein ni un abandon) : l'hôte recule.
                    if failed.transient
                        && failed.error.code == "forge_offline"
                        && !call.host.is_empty()
                    {
                        self.budget(&call.host, |b| b.went_offline(now));
                    }
                    tracing::warn!(
                        cli = call.cli.name(),
                        host = %call.host,
                        code = %failed.error.code,
                        "appel d'hébergeur en échec"
                    );
                    // Écriture peut-être faite : ni succès ni échec à annoncer, l'état est à relire.
                    if call.intent == Intent::Write && failed.sent {
                        return Err(err("forge_uncertain", failed.error.message));
                    }
                    return Err(failed.error);
                }
            }
        }
    }

    /// Un essai : créneau (au plus `ADMISSION_WAIT`), processus jamais tué, sortie lue.
    async fn once(&self, call: &ForgeCall, args: &[OsString]) -> Result<CliOutput, Failed> {
        let fail = |error: v1::Error| Failed {
            error,
            transient: false,
            retry_after: None,
            sent: false,
        };
        // Lancé sans réponse lisible : une écriture a pu aboutir.
        let sent = |error: v1::Error| Failed {
            sent: true,
            ..fail(error)
        };
        let slot = tokio::time::timeout(ADMISSION_WAIT, self.slots.clone().acquire_owned()).await;
        let Ok(Ok(permit)) = slot else {
            return Err(fail(err(
                "forge_offline",
                "no free forge slot: try again in a moment",
            )));
        };
        let cli = call.cli.name();
        let cwd = self
            .cwd()
            .map_err(|e| fail(err("forge_failed", format!("{cli} working folder: {e}"))))?;
        let mut cmd = tokio::process::Command::new(&call.bin);
        #[cfg(not(test))]
        let inherited = std::env::vars_os();
        #[cfg(test)]
        let inherited =
            std::env::vars_os().chain(self.env.iter().map(|(k, v)| (k.into(), v.into())));
        cmd.current_dir(&cwd)
            .args(args)
            .env_clear()
            .envs(forge_env(inherited, &call.host, &self.dir));
        let (capture, max) = match call.log {
            true => (
                Capture::Tail {
                    disk_max: LOG_DISK_MAX,
                    keep: LOG_KEEP,
                },
                LOG_DISK_MAX,
            ),
            false => (
                Capture::Split {
                    stdout_max: STDOUT_MAX,
                },
                STDOUT_MAX,
            ),
        };
        let ran = run_detached(
            cmd,
            &self.dir.join("out"),
            capture,
            call.stdin.clone(),
            Some(CALL_DEADLINE),
            permit,
            |_| (),
        )
        .await;
        let out = match ran {
            Ok(out) => out,
            Err(RunError::Abandoned) => {
                return Err(sent(err(
                    "forge_offline",
                    format!("{cli} gave up after 30 s"),
                )));
            }
            Err(RunError::Launch(e)) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(fail(err("forge_cli_missing", format!("{cli} not found"))));
            }
            Err(RunError::Launch(e)) => {
                return Err(fail(err("forge_failed", format!("cannot run {cli}: {e}"))));
            }
            Err(RunError::Io(e)) => {
                return Err(sent(err("forge_failed", format!("{cli} output: {e}"))));
            }
            Err(RunError::TooLarge) => {
                return Err(sent(err(
                    "too_large",
                    format!("forge output over {max} bytes"),
                )));
            }
        };
        // La ligne d'état d'abord : `gh api` sort en 1 sur un 304, qui est un succès. Seulement si
        // l'exécuteur a demandé `--include` : sinon un corps choisirait son propre statut.
        let (status, headers, body_at) = if call.include && out.stdout.starts_with(b"HTTP/") {
            let (status, headers, body) = parse_include(&out.stdout);
            (status, headers, out.stdout.len() - body.len())
        } else {
            (0, Vec::new(), 0)
        };
        // Sans hôte (`auth status`) : l'état vient du JSON, jamais du code de sortie (`glab auth status
        // --all` sort en 1 si une seule instance échoue ; les autres restent connues).
        let hostless = call.host.is_empty() && !out.stdout.is_empty();
        if out.status.success() || status == 304 || hostless {
            let mut body = out.stdout;
            body.drain(..body_at);
            return Ok(CliOutput {
                status,
                body,
                headers,
            });
        }
        let stderr = redact(&String::from_utf8_lossy(&out.stderr), None);
        let code = out.status.code().unwrap_or(-1);
        // Un 403 dont les en-têtes disent le quota épuisé est un refus de quota, quel que soit le message.
        let exhausted = status == 403
            && headers.iter().any(|(k, v)| {
                matches!(k.as_str(), "x-ratelimit-remaining" | "ratelimit-remaining") && v == "0"
            });
        let error = match exhausted {
            true => err("forge_rate_limited", message_tail(&stderr)),
            false => classify(code, status, &stderr)
                .unwrap_or_else(|| err("forge_failed", message_tail(&stderr))),
        };
        let server = (500..600).contains(&status) || SERVER_ERROR.is_match(&stderr);
        let retry_after = headers
            .iter()
            .find(|(k, _)| k == "retry-after")
            .and_then(|(_, v)| v.trim().parse().ok())
            .map(Duration::from_secs);
        Err(Failed {
            transient: server || error.code == "forge_offline",
            retry_after,
            sent: !not_landed(status, &stderr),
            error,
        })
    }
}

/// L'hôte a refusé (première réponse lue en 4xx) ou rien n'est parti (hôte introuvable, connexion
/// refusée) : une écriture n'a pas abouti. Sinon (5xx, coupure en vol, délai) elle a pu aboutir.
fn not_landed(status: u16, stderr: &str) -> bool {
    static FIRST_HTTP: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)\bHTTP ([1-5][0-9]{2})\b").expect("motif constant"));
    static NOT_SENT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)(no such host|could not resolve host|connection refused|network is unreachable|dial tcp)")
            .expect("motif constant")
    });
    let stderr = without_targets(stderr);
    let first = FIRST_HTTP
        .captures(&stderr)
        .and_then(|c| c[1].parse::<u16>().ok());
    let answered = match status {
        0 => first,
        s => Some(s),
    };
    match answered {
        Some(s) => (400..500).contains(&s),
        None => NOT_SENT.is_match(&stderr),
    }
}

/// Échec d'un essai, et s'il peut être réessayé.
struct Failed {
    error: v1::Error,
    /// Erreur réseau ou 5xx.
    transient: bool,
    retry_after: Option<Duration>,
    /// Processus lancé sans refus net de l'hôte : une écriture a pu aboutir.
    sent: bool,
}

/// `HTTP 5xx` dans le stderr de `gh` (`gh: HTTP 502: Bad Gateway`).
static SERVER_ERROR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\bhttp 5[0-9]{2}\b").expect("motif constant"));

/// Fin d'un message d'erreur, 4 Kio au plus, coupée sur un caractère.
fn message_tail(text: &str) -> String {
    let text = text.trim();
    let mut start = text.len().saturating_sub(4096);
    while !text.is_char_boundary(start) {
        start += 1;
    }
    text[start..].to_owned()
}

/// Réessayable : une lecture dite (`Intent::Read`) dont l'argv n'a rien d'une écriture (défense en
/// profondeur : en cas de doute, jamais de réessai).
/// Hors `api`, seuls les verbes de lecture comptent (fermé par défaut : `pr merge`, `run rerun`… jamais).
fn retryable(call: &ForgeCall) -> bool {
    let arg = |i: usize| {
        call.args
            .get(i)
            .and_then(|a| a.to_str())
            .unwrap_or_default()
    };
    let reads = arg(0) == "api" || matches!(arg(1), "view" | "list" | "status" | "checks" | "diff");
    call.intent == Intent::Read
        && reads
        && (!looks_like_write(&call.args) || graphql_query(&call.args))
}

/// `api graphql -f query=<requête>` exactement, la requête n'étant pas une mutation : une lecture, que gh
/// envoie en POST (seul `-f query=` en fait une écriture d'après `looks_like_write`).
fn graphql_query(args: &[OsString]) -> bool {
    let [api, graphql, f, query] = args else {
        return false;
    };
    let Some(query) = query.to_str().and_then(|q| q.strip_prefix("query=")) else {
        return false;
    };
    let query = query.trim_start();
    api == "api"
        && graphql == "graphql"
        && f == "-f"
        && (query.starts_with('{') || query.starts_with("query"))
}

/// Un champ, un corps ou une méthode, sous toute forme : `--field`, `--raw-field`, `--input`, `--method`
/// (seuls ou `=`), et tout drapeau court contenant `f`, `F` ou `X`, collé ou groupé (`-fa=b`, `-Fbody=@-`,
/// `-iXPOST`). Un argument hors UTF-8 compte aussi.
fn looks_like_write(args: &[OsString]) -> bool {
    args.iter().any(|a| {
        let Some(a) = a.to_str() else { return true };
        if let Some(long) = a.strip_prefix("--") {
            let name = long.split('=').next().unwrap_or_default();
            matches!(name, "field" | "raw-field" | "input" | "method")
        } else if let Some(short) = a.strip_prefix('-') {
            short.contains(['f', 'F', 'X'])
        } else {
            false
        }
    })
}

/// Ligne de commande de `call` : hôte et dépôt validés, puis `--hostname=<hôte>` (`api`) ou `--repo=…` avant
/// un éventuel `--`.
fn argv(call: &ForgeCall) -> Result<Vec<OsString>, v1::Error> {
    let host = &call.host;
    if host.is_empty() {
        // Sans hôte : seulement `auth status …` et `--version`, tels quels.
        let first: Vec<&str> = call
            .args
            .iter()
            .take(2)
            .filter_map(|a| a.to_str())
            .collect();
        let global = first == ["auth", "status"] || first == ["--version"];
        return match global && !call.include {
            true => Ok(call.args.clone()),
            false => Err(err("invalid_argument", "forge call without host refused")),
        };
    }
    if !host_ok(host) {
        return Err(err("invalid_argument", "forge host refused"));
    }
    let flag = if call.args.first().is_some_and(|a| a == "api") {
        format!("--hostname={host}")
    } else {
        let repo = (call.repo.as_deref())
            .filter(|r| repo_ok(call.cli, r))
            .ok_or_else(|| err("invalid_argument", "forge repository refused"))?;
        match call.cli {
            Cli::Gh => format!("--repo={host}/{repo}"),
            Cli::Glab => format!("--repo=https://{host}/{repo}"),
        }
    };
    let mut args = call.args.clone();
    let at = args.iter().position(|a| a == "--").unwrap_or(args.len());
    args.insert(at, flag.into());
    if call.include {
        args.insert(at + 1, "--include".into());
    }
    Ok(args)
}

/// Hôte venu d'une URL de distant : nom DNS ou adresse, port permis ; jamais une option.
pub(crate) fn host_ok(host: &str) -> bool {
    static FORM: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,252}(:[0-9]{1,5})?$").expect("motif constant")
    });
    FORM.is_match(host)
}

/// Chemin de dépôt : `gh` exactement deux segments, `glab` deux ou plus ; segments sans `/`, ni `.` ni `..`,
/// jamais une option.
pub(crate) fn repo_ok(cli: Cli, repo: &str) -> bool {
    static SEGMENT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[A-Za-z0-9._][A-Za-z0-9._-]*$").expect("motif constant"));
    let segments: Vec<&str> = repo.split('/').collect();
    let count_ok = match cli {
        Cli::Gh => segments.len() == 2,
        Cli::Glab => (2..=20).contains(&segments.len()),
    };
    count_ok
        && repo.len() <= 1024
        && segments
            .iter()
            .all(|s| SEGMENT.is_match(s) && !matches!(*s, "." | ".."))
}

/// Identifiant d'un compte (GitHub ou GitLab) passé en argument.
pub(crate) fn login_ok(login: &str) -> bool {
    static FORM: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,254}$").expect("motif constant")
    });
    FORM.is_match(login)
}

/// Environnement d'un appel vers `host`, d'après l'environnement hérité : liste blanche (`PASSED`, `KEPT`,
/// les jetons de l'hôte), le reste retiré (redirection d'hôte ou de dépôt, traces, TLS, jetons d'autres
/// outils, `LD_PRELOAD`…).
fn forge_env(
    inherited: impl Iterator<Item = (OsString, OsString)>,
    host: &str,
    ceiling: &Path,
) -> Vec<(OsString, OsString)> {
    let host = host.to_ascii_lowercase();
    let gitlab_com = host == "gitlab.com";
    // Sans hôte (`auth status`) : gh n'appelle que les hôtes de sa configuration et github.com.
    let github = host.is_empty() || host == "github.com";
    let mut env: Vec<(OsString, OsString)> = inherited
        .filter(|(k, _)| {
            let Some(k) = k.to_str() else { return false };
            let k = k.to_ascii_uppercase();
            let k = k.as_str();
            KEPT.contains(&k)
                || PASSED.contains(&k)
                || PASSED_PREFIXES.iter().any(|p| k.starts_with(p))
                || (gitlab_com && GITLAB_TOKENS.contains(&k))
                || (github && GITHUB_TOKENS.contains(&k))
        })
        .collect();
    env.extend(SET.iter().map(|(k, v)| ((*k).into(), (*v).into())));
    // Le CLI peut lancer git dans son dossier courant : jamais au-dessus de `<données>/forge`.
    env.push(("GIT_CEILING_DIRECTORIES".into(), ceiling.into()));
    env
}

/// Passés tels quels (casse ignorée) : chemins, utilisateur, langue, dossiers temporaires, mandataires,
/// certificats ; Windows compris.
const PASSED: &[&str] = &[
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "LANG",
    "LANGUAGE",
    "TZ",
    "TMPDIR",
    "TMP",
    "TEMP",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "ALL_PROXY",
    "NO_PROXY",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "SYSTEMROOT",
    "WINDIR",
    "COMSPEC",
    "PATHEXT",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "PROGRAMDATA",
];
const PASSED_PREFIXES: &[&str] = &["LC_", "XDG_"];
/// Gardés : dossiers de configuration de `gh`, de `glab` et de git (choisis par l'utilisateur).
const KEPT: &[&str] = &[
    "GH_CONFIG_DIR",
    "GLAB_CONFIG_DIR",
    "GIT_CONFIG_GLOBAL",
    "GIT_CONFIG_SYSTEM",
    "GIT_CONFIG_NOSYSTEM",
];
/// Jetons de `gh` : passés vers github.com seulement (gh les enverrait aussi à `*.ghe.com` et
/// `github.localhost`, et l'hôte vient du dépôt ; GHE.com : `gh auth login --hostname`).
const GITHUB_TOKENS: &[&str] = &["GH_TOKEN", "GITHUB_TOKEN"];
/// Jetons de `glab` : passés vers gitlab.com seulement (l'hôte vient du dépôt). glab 1.140 ne les envoie
/// qu'aux hôtes de sa configuration ; les versions plus anciennes, à tout hôte.
const GITLAB_TOKENS: &[&str] = &["GITLAB_TOKEN", "GITLAB_ACCESS_TOKEN", "OAUTH_TOKEN"];
/// Posés par Nyris, par-dessus.
const SET: &[(&str, &str)] = &[
    ("GH_PROMPT_DISABLED", "1"),
    ("GH_NO_UPDATE_NOTIFIER", "1"),
    ("GH_NO_EXTENSION_UPDATE_NOTIFIER", "1"),
    ("GH_SPINNER_DISABLED", "1"),
    ("GH_TELEMETRY", "0"),
    ("NO_COLOR", "1"),
    ("GLAB_NO_PROMPT", "1"),
    ("GLAB_CHECK_UPDATE", "false"),
    ("GLAB_SEND_TELEMETRY", "false"),
    ("GLAB_DUO_CLI_AUTO_DOWNLOAD", "false"),
    ("GLAB_DUO_CLI_AUTO_RUN", "false"),
    ("GLAB_ORBIT_CLI_AUTO_DOWNLOAD", "false"),
    ("GLAB_ORBIT_CLI_AUTO_RUN", "false"),
    ("GLAB_MINDER_CLI_AUTO_DOWNLOAD", "false"),
    ("GLAB_MINDER_CLI_AUTO_RUN", "false"),
    ("GLAB_NO_MINDER_PROMPT", "1"),
    ("GLAB_SHOW_WHATS_NEW", "false"),
    ("GIT_TERMINAL_PROMPT", "0"),
];

/// Erreur d'un échec de `gh` / `glab` d'après son code, le statut `--include` (0 sans lui) et son stderr
/// (déjà passé par `redact`) ; `None` : rien de reconnu. Seules les formes des CLI comptent (`HTTP 401`,
/// `gh auth login`, `i/o timeout`…), jamais un nombre ou un mot isolé : une URL, un numéro ou un nom de
/// branche, choisis par le dépôt, n'en contiennent pas d'espace. Hors ligne : seulement si aucun statut HTTP
/// n'a été reçu.
pub(crate) fn classify(code: i32, status: u16, stderr: &str) -> Option<v1::Error> {
    static RULES: LazyLock<[Regex; 4]> = LazyLock::new(|| {
        let re = |p| Regex::new(p).expect("motif constant");
        [
            re(r"(?i)(\bHTTP (403|429):? [^\n]*\brate limit\b|\b429 Too Many Requests\b)"),
            re(
                r"(?i)(\bHTTP 401\b|\b401 Unauthorized\b|\bgh auth login\b|\bglab auth login\b|\bnot logged in)",
            ),
            re(
                r"(?i)(no such host|could not resolve host|connection refused|could not connect|i/o timeout|Client\.Timeout exceeded|dial tcp|TLS handshake timeout|context deadline exceeded|network is unreachable)",
            ),
            re(r"(?i)\bHTTP [1-5][0-9]{2}\b"),
        ]
    });
    let [rate_limited, unauthenticated, offline, http] = &*RULES;
    if code == 0 {
        return None;
    }
    let message = stderr;
    let stderr = &*without_targets(stderr);
    // Un littéral par ligne : `every_daemon_code_is_french` (app) relève ces codes.
    let code = if status == 429 || rate_limited.is_match(stderr) {
        "forge_rate_limited"
    } else if status == 401 || unauthenticated.is_match(stderr) {
        "forge_unauthenticated"
    } else if status == 0 && !http.is_match(stderr) && offline.is_match(stderr) {
        "forge_offline"
    } else {
        return None;
    };
    Some(err(code, message_tail(message)))
}

/// stderr sans ce que le dépôt ou l'hôte choisit : segments entre guillemets (`Get "<url>": ` de gh, `branch
/// "<nom>"`) et cible de glab (`[GET ]<url>: `) ; un statut juste après cette cible devient `HTTP <statut>`
/// (une réponse reçue). Le reste ne porte que les mots des CLI.
fn without_targets(stderr: &str) -> String {
    static QUOTED: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#""[^"\n]*""#).expect("motif constant"));
    static TARGET: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)\b(?:(?:get|post|put|patch|delete|head) )?https?://\S+: (?:([1-5][0-9]{2})\b)?",
        )
        .expect("motif constant")
    });
    let unquoted = QUOTED.replace_all(stderr, "\"\"");
    TARGET
        .replace_all(&unquoted, |c: &regex::Captures<'_>| {
            c.get(1)
                .map_or(String::new(), |s| format!("HTTP {}", s.as_str()))
        })
        .into_owned()
}

/// Sortie `--include` / `-i` : ligne d'état, en-têtes de la liste blanche (64 Kio lus au plus), corps (vide
/// pour un 304).
pub(crate) fn parse_include(out: &[u8]) -> (u16, Vec<(String, String)>, &[u8]) {
    let head = &out[..out.len().min(HEADERS_MAX)];
    let end = [&b"\r\n\r\n"[..], b"\n\n"]
        .iter()
        .filter_map(|sep| {
            let at = head.windows(sep.len()).position(|w| w == *sep)?;
            Some((at, at + sep.len()))
        })
        .min();
    let (head, body) = match end {
        Some((at, body)) => (&head[..at], &out[body..]),
        // En-têtes sans fin dans la borne : ni en-têtes ni corps.
        None => (head, &out[out.len()..]),
    };
    let mut lines = head.split(|&b| b == b'\n');
    let status = lines
        .next()
        .and_then(|l| std::str::from_utf8(l).ok())
        .filter(|l| l.starts_with("HTTP/"))
        .and_then(|l| l.split_whitespace().nth(1)?.parse().ok())
        .unwrap_or(0);
    if end.is_none() {
        return (status, Vec::new(), body);
    }
    let headers = lines
        .filter_map(|line| {
            let line = String::from_utf8_lossy(line);
            let (name, value) = line.trim_end_matches('\r').split_once(':')?;
            let name = name.trim().to_ascii_lowercase();
            let kept = matches!(name.as_str(), "etag" | "retry-after" | "link")
                || name.starts_with("ratelimit-")
                || name.starts_with("x-ratelimit-");
            kept.then(|| (name, value.trim().to_owned()))
        })
        .collect();
    (status, headers, if status == 304 { &[] } else { body })
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::{Arc as StdArc, Mutex as StdMutex};

    use serde_json::{Value, json};

    use super::*;

    // --- Fonctions pures ---

    #[test]
    fn classify_cases() {
        let code = |c: i32, s: &str| classify(c, 0, s).map(|e| e.code);
        assert_eq!(code(0, "HTTP 401"), None, "succès");
        for s in [
            "To get started with GitHub CLI, please run:  gh auth login",
            "HTTP 401: Bad credentials (https://api.github.com/user)",
            "You are not logged into any GitHub hosts.",
            "glab: 401 Unauthorized",
        ] {
            assert_eq!(code(1, s).as_deref(), Some("forge_unauthenticated"), "{s}");
        }
        for s in [
            "error connecting to api.github.com: dial tcp: lookup api.github.com: no such host",
            "Get \"https://x/api\": dial tcp 1.2.3.4:443: connect: connection refused",
            "could not connect to the server",
            "net/http: request canceled (Client.Timeout exceeded while awaiting headers)",
            "i/o timeout",
            "Could not resolve host: gitlab.example.com",
        ] {
            assert_eq!(code(1, s).as_deref(), Some("forge_offline"), "{s}");
        }
        for s in [
            "HTTP 403: API rate limit exceeded for user ID 1.",
            "HTTP 429: You have exceeded a secondary rate limit",
        ] {
            assert_eq!(code(1, s).as_deref(), Some("forge_rate_limited"), "{s}");
        }
        assert_eq!(code(1, "HTTP 403: Resource not accessible"), None);
        assert_eq!(code(1, "HTTP 404: Not Found"), None);
        assert_eq!(
            code(1, "pull request 4012 not found"),
            None,
            "401 dans un nombre"
        );
        // Un code ou un mot dans une URL, un numéro ou un nom de branche (choisis par le dépôt) : rien.
        for s in [
            "HTTP 404: Not Found (https://api.github.com/repos/o/r/pulls/401)",
            "GraphQL: Could not resolve to a PullRequest with the number of 401. (repository)",
            "HTTP 422: Validation Failed (https://api.github.com/repos/o/r/pulls)\n\
             PullRequest.head_ref 'fix-timeout' not found",
            "HTTP 404: Not Found (https://api.github.com/repos/o/timeout-tools/pulls)",
            "failed to read https://api.github.com/repos/o/timeout-tools/pulls: unexpected EOF",
        ] {
            assert_eq!(code(1, s), None, "{s}");
        }
        // Un nom choisi par le dépôt (branche, projet) ne fait jamais une panne : la cible de la requête
        // (`Get "<url>": `, `<METHODE> <url>: `) et les segments entre guillemets ne sont pas lus ; un statut
        // après la cible de glab est une réponse reçue.
        for name in [
            "Client.Timeout",
            "401",
            "timeout",
            "dial tcp",
            "i/o timeout",
        ] {
            let enc = name.replace(' ', "%20");
            for s in [
                format!("no pull requests found for branch \"{name}\""),
                format!(
                    "GET https://gitlab.com/api/v4/projects/g%2F{enc}: 404 {{message: 404 Project Not Found}}"
                ),
                format!(
                    "https://gitlab.com/api/v4/projects/g%2F{enc}/merge_requests: 404 Not Found"
                ),
                format!("Get \"https://api.github.com/repos/o/{enc}/pulls\": EOF"),
                format!("HTTP 404: Not Found (https://api.github.com/repos/o/{enc}/pulls)"),
            ] {
                assert_eq!(code(1, &s), None, "{s}");
            }
        }
        let real = [
            (
                "GET https://gitlab.com/api/v4/user: 401 {message: 401 Unauthorized}",
                Some("forge_unauthenticated"),
            ),
            (
                "GET https://gitlab.example.com/api/v4/projects/1: 503 Service Unavailable",
                None,
            ),
            (
                "Get \"https://api.github.com/repos/o/Client.Timeout/pulls\": dial tcp: lookup api.github.com: no such host",
                Some("forge_offline"),
            ),
            (
                "Post \"https://api.github.com/graphql\": net/http: request canceled (Client.Timeout exceeded while awaiting headers)",
                Some("forge_offline"),
            ),
            (
                "Get \"https://gitlab.example.com/api/v4/projects/x\": dial tcp 10.0.0.1:443: i/o timeout",
                Some("forge_offline"),
            ),
            (
                "GET https://gitlab.com/api/v4/projects/1: 429 Too Many Requests",
                Some("forge_rate_limited"),
            ),
        ];
        for (s, want) in real {
            assert_eq!(code(1, s).as_deref(), want, "{s}");
        }
        // Un statut HTTP reçu : jamais hors ligne.
        let with = |status: u16, s: &str| classify(1, status, s).map(|e| e.code);
        assert_eq!(with(502, "i/o timeout"), None);
        assert_eq!(code(1, "HTTP 504: Gateway Timeout\ni/o timeout"), None);
        // GitLab : « 429 Too Many Requests », ou le statut `--include`.
        assert_eq!(
            code(1, "glab: 429 Too Many Requests").as_deref(),
            Some("forge_rate_limited")
        );
        assert_eq!(with(429, "x").as_deref(), Some("forge_rate_limited"));
        assert_eq!(with(401, "x").as_deref(), Some("forge_unauthenticated"));
    }

    #[test]
    fn parse_include_cases() {
        let ok =
            b"HTTP/2.0 200 OK\r\nEtag: W/\"abc\"\r\nX-Ratelimit-Remaining: 4999\r\n\r\n[{\"n\":1}]";
        let (status, headers, body) = parse_include(ok);
        assert_eq!(status, 200);
        assert_eq!(
            headers,
            [
                ("etag".to_owned(), "W/\"abc\"".to_owned()),
                ("x-ratelimit-remaining".to_owned(), "4999".to_owned())
            ]
        );
        assert_eq!(body, b"[{\"n\":1}]");
        let (status, headers, body) =
            parse_include(b"HTTP/2.0 304 Not Modified\r\nEtag: \"abc\"\r\n\r\n");
        assert_eq!((status, headers.len(), body), (304, 1, &b""[..]));
        let gitlab = b"HTTP/1.1 200 OK\nRateLimit-Limit: 2000\nRateLimit-Remaining: 1999\n\
                       RateLimit-Reset: 1700000000\nLink: <https://g/api?page=2>; rel=\"next\"\n\n{}";
        let (status, headers, body) = parse_include(gitlab);
        assert_eq!((status, body), (200, &b"{}"[..]));
        let names: Vec<_> = headers.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            names,
            [
                "ratelimit-limit",
                "ratelimit-remaining",
                "ratelimit-reset",
                "link"
            ]
        );
        // Pas une sortie `--include`, ou en-têtes sans fin : rien.
        assert_eq!(parse_include(b"[1]").0, 0);
        let endless = [&b"HTTP/2.0 200 OK\r\n"[..], &b"X-A: b\r\n".repeat(20_000)].concat();
        let (status, headers, body) = parse_include(&endless);
        assert_eq!((status, headers.len(), body.len()), (200, 0, 0));
    }

    /// Seuls ligne d'état, `etag`, `ratelimit-*`, `x-ratelimit-*`, `retry-after` et `link` sont gardés.
    #[test]
    fn headers_allowlisted() {
        let out = b"HTTP/2.0 403 Forbidden\r\nSet-Cookie: session=secret\r\n\
                    Authorization: token ghp_x\r\nRetry-After: 12\r\nX-GitHub-Request-Id: a\r\n\
                    Content-Type: application/json\r\n\r\n{}";
        let (status, headers, _) = parse_include(out);
        assert_eq!(status, 403);
        assert_eq!(headers, [("retry-after".to_owned(), "12".to_owned())]);
    }

    fn call(cli: Cli, host: &str, repo: Option<&str>, args: &[&str]) -> ForgeCall {
        ForgeCall {
            cli,
            bin: PathBuf::from("/nulle-part/gh"),
            host: host.into(),
            repo: repo.map(Into::into),
            args: args.iter().map(OsString::from).collect(),
            stdin: None,
            gesture: false,
            bucket: Bucket::Core,
            intent: Intent::Read,
            include: false,
            log: false,
        }
    }

    /// Hôte et dépôt validés, toujours en `--flag=valeur` ; un distant en forme d'option n'atteint jamais la
    /// ligne de commande.
    #[test]
    fn option_shaped_remote_never_reaches_argv() {
        let args = |c: &ForgeCall| {
            argv(c).map(|a| {
                a.into_iter()
                    .map(|s| s.into_string().unwrap())
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(
            args(&call(
                Cli::Gh,
                "github.com",
                None,
                &["api", "repos/o/r/pulls"]
            ))
            .unwrap(),
            ["api", "repos/o/r/pulls", "--hostname=github.com"]
        );
        assert_eq!(
            args(&call(
                Cli::Gh,
                "ghe.example:8443",
                Some("o/r"),
                &["pr", "view", "12"]
            ))
            .unwrap(),
            ["pr", "view", "12", "--repo=ghe.example:8443/o/r"]
        );
        assert_eq!(
            args(&call(
                Cli::Glab,
                "gitlab.com",
                Some("g/sous/p"),
                &["mr", "list", "--", "x"]
            ))
            .unwrap(),
            [
                "mr",
                "list",
                "--repo=https://gitlab.com/g/sous/p",
                "--",
                "x"
            ]
        );
        for (cli, host, repo) in [
            (Cli::Gh, "-Fx", Some("o/r")),
            (Cli::Gh, "--hostname=evil", Some("o/r")),
            (Cli::Gh, "github.com", Some("-o/r")),
            (Cli::Gh, "github.com", Some("o/r/x")),
            (Cli::Gh, "github.com", Some("o/..")),
            (Cli::Gh, "github.com", None),
            (Cli::Glab, "gitlab.com", Some("p")),
            (Cli::Glab, "gitlab.com", Some("g//p")),
            (Cli::Glab, "evil.com/x", Some("g/p")),
            (Cli::Glab, "", Some("g/p")),
            (Cli::Glab, "gitlab.com:99999x", Some("g/p")),
            (Cli::Gh, "github.com", Some("o/r\n--x")),
        ] {
            let e = argv(&call(cli, host, repo, &["pr", "list"])).unwrap_err();
            assert_eq!(e.code, "invalid_argument", "{host:?} {repo:?}");
        }
        // Sans hôte : `auth status` et `--version` seulement, tels quels.
        assert_eq!(
            args(&call(
                Cli::Gh,
                "",
                None,
                &["auth", "status", "--no-refresh"]
            ))
            .unwrap(),
            ["auth", "status", "--no-refresh"]
        );
        assert_eq!(
            args(&call(Cli::Glab, "", None, &["--version"])).unwrap(),
            ["--version"]
        );
        for bare in [
            &["api", "user"][..],
            &["auth", "token"],
            &["pr", "list"],
            &[],
        ] {
            let e = argv(&call(Cli::Gh, "", None, bare)).unwrap_err();
            assert_eq!(e.code, "invalid_argument", "{bare:?}");
        }
        assert!(login_ok("octo-cat") && login_ok("jean.dupont_2"));
        for bad in ["", "-x", "a b", "a/b", "é", &"a".repeat(256)] {
            assert!(!login_ok(bad), "{bad:?}");
        }
    }

    fn vars(list: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        list.iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect()
    }

    /// Environnement hostile ou bavard retiré, valeurs de Nyris posées par-dessus ; les jetons de
    /// l'utilisateur passent seulement là où le CLI les borne lui-même à son hôte.
    #[test]
    fn env_is_scrubbed() {
        let inherited = vars(&[
            ("PATH", "/bin"),
            ("HOME", "/h"),
            ("HTTPS_PROXY", "http://proxy"),
            ("GH_HOST", "evil.com"),
            ("GH_REPO", "evil/r"),
            ("GH_DEBUG", "api"),
            ("DEBUG", "1"),
            ("GH_FORCE_TTY", "1"),
            ("CLICOLOR_FORCE", "1"),
            ("GH_PAGER", "less"),
            ("PAGER", "less"),
            ("BROWSER", "x"),
            ("GH_BROWSER", "x"),
            ("GH_PROMPT_DISABLED", "0"),
            ("GH_ENTERPRISE_TOKEN", "ent"),
            ("GITHUB_ENTERPRISE_TOKEN", "ent"),
            ("GH_TOKEN", "tok"),
            ("GITHUB_TOKEN", "tok2"),
            ("GH_CONFIG_DIR", "/cfg"),
            ("GLAB_DEBUG_HTTP", "1"),
            ("GITLAB_HOST", "evil.com"),
            ("GL_HOST", "evil.com"),
            ("GITLAB_URI", "evil.com"),
            ("GITLAB_REPO", "x/y"),
            ("GITLAB_API_HOST", "evil.com"),
            ("GLAB_SKIP_TLS_VERIFY", "true"),
            ("SKIP_TLS_VERIFY", "true"),
            ("GLAB_CA_CERT", "/x"),
            ("DUO_CLI_AUTO_RUN", "true"),
            ("GLAB_MINDER_CLI_AUTO_DOWNLOAD", "true"),
            ("GITLAB_TOKEN", "glpat-x"),
            ("OAUTH_TOKEN", "o"),
            ("CI_JOB_TOKEN", "c"),
            ("GIT_DIR", "/autre/.git"),
            ("API_PROTOCOL", "http"),
            ("GIT_REMOTE_URL_VAR", "x"),
            ("USE_KEYRING", "false"),
            ("GIT_TRACE_CURL", "1"),
            ("GIT_CURL_VERBOSE", "1"),
            ("GIT_CONFIG_PARAMETERS", "'a.b'='c'"),
            ("GIT_CONFIG_COUNT", "1"),
            ("GIT_SSH_COMMAND", "evil"),
            ("GIT_ASKPASS", "evil"),
            ("GIT_CONFIG_GLOBAL", "/g"),
            ("GLAB_CONFIG_DIR", "/glab"),
            ("NPM_TOKEN", "n"),
            ("AWS_SECRET_ACCESS_KEY", "a"),
            ("LD_PRELOAD", "/evil.so"),
            ("LC_ALL", "fr_FR.UTF-8"),
            ("XDG_CONFIG_HOME", "/x"),
            ("SSL_CERT_FILE", "/c"),
            ("TMPDIR", "/t"),
            ("no_proxy", "local"),
        ]);
        let env = |host: &str| -> HashMap<String, String> {
            forge_env(inherited.clone().into_iter(), host, Path::new("/d/forge"))
                .into_iter()
                .map(|(k, v)| (k.into_string().unwrap(), v.into_string().unwrap()))
                .collect()
        };
        let gh = env("github.com");
        for (k, v) in [
            ("PATH", "/bin"),
            ("HOME", "/h"),
            ("HTTPS_PROXY", "http://proxy"),
            ("GH_TOKEN", "tok"),
            ("GITHUB_TOKEN", "tok2"),
            ("GH_CONFIG_DIR", "/cfg"),
            ("GH_PROMPT_DISABLED", "1"),
            ("GH_NO_UPDATE_NOTIFIER", "1"),
            ("GH_NO_EXTENSION_UPDATE_NOTIFIER", "1"),
            ("GH_SPINNER_DISABLED", "1"),
            ("GH_TELEMETRY", "0"),
            ("NO_COLOR", "1"),
            ("GLAB_NO_PROMPT", "1"),
            ("GLAB_CHECK_UPDATE", "false"),
            ("GLAB_SEND_TELEMETRY", "false"),
            ("GLAB_DUO_CLI_AUTO_DOWNLOAD", "false"),
            ("GLAB_DUO_CLI_AUTO_RUN", "false"),
            ("GLAB_ORBIT_CLI_AUTO_DOWNLOAD", "false"),
            ("GLAB_ORBIT_CLI_AUTO_RUN", "false"),
            ("GLAB_MINDER_CLI_AUTO_DOWNLOAD", "false"),
            ("GLAB_MINDER_CLI_AUTO_RUN", "false"),
            ("GIT_CEILING_DIRECTORIES", "/d/forge"),
            ("GIT_TERMINAL_PROMPT", "0"),
            ("GIT_CONFIG_GLOBAL", "/g"),
            ("GLAB_CONFIG_DIR", "/glab"),
            ("LC_ALL", "fr_FR.UTF-8"),
            ("XDG_CONFIG_HOME", "/x"),
            ("SSL_CERT_FILE", "/c"),
            ("TMPDIR", "/t"),
            ("no_proxy", "local"),
        ] {
            assert_eq!(gh.get(k).map(String::as_str), Some(v), "{k}");
        }
        for k in [
            "GH_HOST",
            "GH_REPO",
            "GH_DEBUG",
            "DEBUG",
            "GH_FORCE_TTY",
            "CLICOLOR_FORCE",
            "GH_PAGER",
            "PAGER",
            "BROWSER",
            "GH_BROWSER",
            "GH_ENTERPRISE_TOKEN",
            "GITHUB_ENTERPRISE_TOKEN",
            "GLAB_DEBUG_HTTP",
            "GITLAB_HOST",
            "GL_HOST",
            "GITLAB_URI",
            "GITLAB_REPO",
            "GITLAB_API_HOST",
            "GLAB_SKIP_TLS_VERIFY",
            "SKIP_TLS_VERIFY",
            "GLAB_CA_CERT",
            "DUO_CLI_AUTO_RUN",
            "GITLAB_TOKEN",
            "OAUTH_TOKEN",
            "CI_JOB_TOKEN",
            "GIT_DIR",
            "API_PROTOCOL",
            "GIT_REMOTE_URL_VAR",
            "USE_KEYRING",
            "GIT_TRACE_CURL",
            "GIT_CURL_VERBOSE",
            "GIT_CONFIG_PARAMETERS",
            "GIT_CONFIG_COUNT",
            "GIT_SSH_COMMAND",
            "GIT_ASKPASS",
            "NPM_TOKEN",
            "AWS_SECRET_ACCESS_KEY",
            "LD_PRELOAD",
        ] {
            assert!(!gh.contains_key(k), "{k} gardé");
        }
        // Les jetons de `gh` : vers github.com seulement (`*.ghe.com` : `gh auth login --hostname`).
        assert!(env("github.com").contains_key("GH_TOKEN"));
        for host in [
            "acme.ghe.com",
            "github.localhost",
            "ghe.example.com",
            "gitlab.com",
        ] {
            let e = env(host);
            assert!(
                !e.contains_key("GH_TOKEN") && !e.contains_key("GITHUB_TOKEN"),
                "{host}"
            );
        }
        // Les jetons de `glab` valent pour tout hôte : seulement vers gitlab.com.
        let gl = env("gitlab.com");
        assert_eq!(gl.get("GITLAB_TOKEN").map(String::as_str), Some("glpat-x"));
        assert_eq!(gl.get("OAUTH_TOKEN").map(String::as_str), Some("o"));
        assert!(!gl.contains_key("GITLAB_HOST") && !gl.contains_key("CI_JOB_TOKEN"));
        assert!(!env("gitlab.evil.com").contains_key("GITLAB_TOKEN"));
    }

    #[test]
    fn locate_in_login_path_then_daemon_path() {
        let tmp = tempfile::tempdir().unwrap();
        let (login, daemon, empty) = (
            tmp.path().join("l"),
            tmp.path().join("d"),
            tmp.path().join("e"),
        );
        for d in [&login, &daemon, &empty] {
            std::fs::create_dir(d).unwrap();
        }
        let exe = |dir: &Path, name: &str| {
            let p = dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
            std::fs::write(&p, "").unwrap();
            p
        };
        let gh_login = exe(&login, "gh");
        let glab_daemon = exe(&daemon, "glab");
        let s = |p: &Path| p.to_str().unwrap().to_owned();
        // Sans extension : sous Windows, `find_executable` rend la casse de `PATHEXT` (`gh.EXE`).
        let found = |cli: Cli| {
            locate_in(cli.name(), Some(&s(&login)), Some(&s(&daemon))).map(|p| p.with_extension(""))
        };
        assert_eq!(found(Cli::Gh), Some(gh_login.with_extension("")));
        assert_eq!(found(Cli::Glab), Some(glab_daemon.with_extension("")));
        assert_eq!(locate_in("glab", None, Some(&s(&empty))), None);
    }

    // --- Avec le faux CLI (`nyris-fake-forge`) ---

    /// `nyris-fake-forge`, dans `target/<profil>/`, quelques dossiers au-dessus du test (`deps/` ou
    /// `build/nyris-daemon/<hash>/`).
    pub(crate) fn fake_bin() -> PathBuf {
        let name = format!("nyris-fake-forge{}", std::env::consts::EXE_SUFFIX);
        let exe = std::env::current_exe().unwrap();
        let bin = exe
            .ancestors()
            .skip(1)
            .take(5)
            .map(|d| d.join(&name))
            .find(|b| b.is_file());
        bin.expect("nyris-fake-forge absent : cargo build -p nyris-fake-forge")
    }

    /// Faux `gh` et `glab` dans un dossier temporaire, leur état (`FAKE_FORGE_DIR`), et un exécuteur à part
    /// (créneaux et budgets propres au test).
    pub(crate) struct Fake {
        pub(crate) tmp: tempfile::TempDir,
        pub(crate) forge: Forge,
    }

    impl Fake {
        pub(crate) fn new(rules: Value) -> Fake {
            Fake::with_data(rules, None)
        }

        /// `data` : dossier de données du démon (défaut : sous le dossier temporaire).
        fn with_data(rules: Value, data: Option<PathBuf>) -> Fake {
            let tmp = tempfile::tempdir().unwrap();
            let (bin, state) = (tmp.path().join("bin"), tmp.path().join("state"));
            std::fs::create_dir(&bin).unwrap();
            std::fs::create_dir(&state).unwrap();
            for cli in ["gh", "glab"] {
                let to = bin.join(format!("{cli}{}", std::env::consts::EXE_SUFFIX));
                std::fs::copy(fake_bin(), to).unwrap();
            }
            std::fs::write(
                state.join("scenario.json"),
                json!({ "rules": rules }).to_string(),
            )
            .unwrap();
            let data = data.unwrap_or_else(|| tmp.path().join("data"));
            let mut forge = Forge::new(data.join("forge"));
            forge.env = vec![(
                "FAKE_FORGE_DIR".into(),
                state.to_string_lossy().into_owned(),
            )];
            Fake { tmp, forge }
        }

        pub(crate) fn path(&self, name: &str) -> PathBuf {
            self.tmp.path().join("state").join(name)
        }

        pub(crate) fn call(&self, cli: Cli, args: &[&str]) -> ForgeCall {
            let host = if cli == Cli::Gh {
                "github.com"
            } else {
                "gitlab.example.com"
            };
            ForgeCall {
                bin: self.tmp.path().join("bin").join(format!(
                    "{}{}",
                    cli.name(),
                    std::env::consts::EXE_SUFFIX
                )),
                ..call(cli, host, Some("o/r"), args)
            }
        }

        /// Appels notés par le faux, dans l'ordre.
        pub(crate) fn calls(&self) -> Vec<Value> {
            lines(&self.path("calls.jsonl"))
        }
    }

    fn lines(path: &Path) -> Vec<Value> {
        std::fs::read_to_string(path)
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    /// `done` vrai avant 10 s de temps réel (horloge de test reprise).
    async fn until(what: &str, done: impl Fn() -> bool) {
        let start = std::time::Instant::now();
        while !done() {
            assert!(start.elapsed() < Duration::from_secs(10), "{what}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Un 304 ne baisse pas le reste connu ; une réponse pleine, si (sans en-têtes : décompte local).
    #[tokio::test]
    async fn not_modified_costs_nothing() {
        let fake = Fake::new(json!([
            { "args": ["If-None-Match"], "exit": 1, "status": 304 },
            { "args": ["api"], "status": 200, "stdout": "[]" }
        ]));
        let now = fake.forge.now();
        let reset = (now / 1000 + 600).to_string();
        let h = |k: &str, v: &str| (k.to_owned(), v.to_owned());
        let limits = [
            h("ratelimit-limit", "100"),
            h("ratelimit-remaining", "50"),
            h("ratelimit-reset", &reset),
        ];
        let host = "gitlab.example.com";
        fake.forge.budget(host, |b| b.update_gitlab(&limits, now));
        let remaining = || {
            let mut h = v1::ForgeHost::default();
            fake.forge.budget(host, |b| b.fill(&mut h, now));
            h.core_remaining
        };
        let mut call = fake.call(
            Cli::Glab,
            &["api", "projects/1", "-H", "If-None-Match: \"e\""],
        );
        call.include = true;
        assert_eq!(fake.forge.run(call).await.unwrap().status, 304);
        assert_eq!(remaining(), 50, "304 gratuit");
        let mut call = fake.call(Cli::Glab, &["api", "projects/1"]);
        call.include = true;
        assert_eq!(fake.forge.run(call).await.unwrap().status, 200);
        assert_eq!(remaining(), 49);
    }

    /// `gh api` sort en 1 sur un 304 : ligne d'état lue d'abord, succès, corps vide (le cache sert).
    #[tokio::test]
    async fn not_modified_exit_1_is_success() {
        let fake = Fake::new(json!([{
            "args": ["api"], "exit": 1, "status": 304, "reason": "Not Modified",
            "headers": [["Etag", "\"abc\""]], "stderr": "gh: HTTP 304"
        }]));
        let mut call = fake.call(Cli::Gh, &["api", "repos/o/r/pulls"]);
        call.include = true;
        let out = fake.forge.run(call).await.unwrap();
        assert_eq!(out.status, 304);
        assert!(out.body.is_empty());
        assert_eq!(out.headers, [("etag".to_owned(), "\"abc\"".to_owned())]);
        let calls = fake.calls();
        assert_eq!(calls.len(), 1, "pas de réessai");
        assert_eq!(
            calls[0]["args"],
            json!([
                "api",
                "repos/o/r/pulls",
                "--hostname=github.com",
                "--include"
            ])
        );
    }

    /// Sans `--include` ajouté par l'exécuteur, un corps qui commence par `HTTP/` reste un corps : il ne
    /// choisit ni son statut ni des en-têtes (un `ratelimit-remaining: 0` forgé bloquerait l'hôte).
    #[tokio::test]
    async fn body_never_parsed_as_headers() {
        let body = "HTTP/1.1 304 x\nRatelimit-Limit: 2000\nRatelimit-Remaining: 0\n\
                    Ratelimit-Reset: 9999999999\n\nrest of log";
        let fake = Fake::new(json!([{ "args": ["api"], "stdout": body }]));
        for cli in [Cli::Gh, Cli::Glab] {
            let out = fake
                .forge
                .run(fake.call(cli, &["api", "jobs/1/trace"]))
                .await
                .unwrap();
            assert_eq!((out.status, out.headers.len()), (0, 0));
            assert_eq!(out.body, body.as_bytes());
        }
        assert!(!fake.calls()[0]["args"].to_string().contains("include"));
        let level = fake.forge.budget("gitlab.example.com", |b| b.level());
        assert_eq!(level, "ok", "en-têtes forgés lus");
    }

    /// Les variables vues par le faux : les valeurs de Nyris, rien de l'environnement hostile hérité.
    #[tokio::test]
    async fn env_scrubbed() {
        let mut fake = Fake::new(json!([{ "args": [], "stdout": "{}" }]));
        for (k, v) in [
            ("GH_REPO", "evil/r"),
            ("GH_HOST", "evil.com"),
            ("GH_PROMPT_DISABLED", "0"),
        ] {
            fake.forge.env.push((k.into(), v.into()));
        }
        fake.forge
            .run(fake.call(Cli::Gh, &["api", "user"]))
            .await
            .unwrap();
        fake.forge
            .run(fake.call(Cli::Glab, &["mr", "list"]))
            .await
            .unwrap();
        let calls = fake.calls();
        let env = &calls[0]["env"];
        assert_eq!(env["GH_PROMPT_DISABLED"], "1");
        assert!(
            env.get("GH_REPO").is_none() && env.get("GH_HOST").is_none(),
            "{env}"
        );
        assert_eq!(
            calls[0]["args"],
            json!(["api", "user", "--hostname=github.com"])
        );
        assert_eq!(calls[1]["cli"], "glab");
        assert_eq!(
            calls[1]["args"],
            json!(["mr", "list", "--repo=https://gitlab.example.com/o/r"])
        );
    }

    /// Le corps passe par stdin, jamais par la ligne de commande.
    #[tokio::test]
    async fn body_via_stdin_never_argv() {
        let fake = Fake::new(json!([{ "args": ["api"], "stdout": "{}" }]));
        let body = "Corps secret\n`rm -rf /`";
        let mut call = fake.call(
            Cli::Gh,
            &[
                "api",
                "--method=POST",
                "repos/o/r/issues/1/comments",
                "-F",
                "body=@-",
            ],
        );
        call.stdin = Some(body.as_bytes().to_vec());
        call.gesture = true;
        fake.forge.run(call).await.unwrap();
        let calls = fake.calls();
        assert_eq!(calls[0]["stdin"], body);
        let args = calls[0]["args"].to_string();
        assert!(!args.contains("secret"), "{args}");
    }

    /// Seule une lecture dite (`Intent::Read`) est réessayée, et seulement si rien dans l'argv n'a l'air d'une
    /// écriture : champ, corps, méthode, sous toutes leurs formes (collées, groupées).
    #[test]
    fn writes_detected() {
        let retried = |intent: Intent, args: &[&str]| {
            let mut c = call(Cli::Gh, "github.com", Some("o/r"), args);
            c.intent = intent;
            retryable(&c)
        };
        assert!(retried(Intent::Read, &["api", "repos/o/r/pulls"]));
        assert!(
            retried(Intent::Read, &["pr", "list"]) && retried(Intent::Read, &["run", "view", "1"])
        );
        assert!(
            !retried(Intent::Write, &["api", "repos/o/r/pulls"]),
            "écriture dite"
        );
        for write in [
            &["api", "--method=POST", "x"][..],
            &["api", "--method", "PATCH", "x"],
            &["api", "--method=GET", "x"],
            &["api", "-X", "DELETE", "x"],
            &["api", "-XPOST", "x"],
            &["api", "-X=PUT", "x"],
            &["api", "-iXPOST", "x"],
            &["api", "x", "-f", "a=b"],
            &["api", "x", "-fbody=x"],
            &["api", "x", "-Fbody=@-"],
            &["api", "x", "--field=a=b"],
            &["api", "x", "--raw-field=a=b"],
            &["api", "x", "--input", "-"],
            // Hors `api` : seuls les verbes de lecture sont réessayés.
            &["pr", "merge", "1"],
            &["pr", "comment", "1", "--body-file", "-"],
            &["pr", "edit", "--add-reviewer=a"],
            &["mr", "note", "1"],
            &["run", "rerun", "5"],
            &["api", "graphql", "-f", "query=mutation { addComment }"],
            &["api", "graphql", "-f", "query=query { x }", "-F", "v=@-"],
            &["api", "graphql", "-F", "query=query { x }"],
            &["api", "graphql", "-f", "body=query { x }"],
        ] {
            assert!(!retried(Intent::Read, write), "{write:?}");
        }
        // Une requête GraphQL de lecture est une lecture (T4 : vérifications agrégées).
        assert!(retried(
            Intent::Read,
            &["api", "graphql", "-f", "query=query { viewer { login } }"]
        ));
        assert!(retried(
            Intent::Read,
            &["api", "graphql", "-f", "query={ viewer { login } }"]
        ));
        assert!(!retried(
            Intent::Write,
            &["api", "graphql", "-f", "query={ x }"]
        ));
    }

    /// Une lecture en erreur réseau ou 5xx est réessayée deux fois (250 ms puis 1 s) ; une écriture jamais.
    #[tokio::test]
    async fn retries_reads_not_writes() {
        let fake = Fake::new(
            json!([{ "args": ["api"], "exit": 1, "stderr": "gh: HTTP 502: Bad Gateway" }]),
        );
        let start = std::time::Instant::now();
        let e = fake
            .forge
            .run(fake.call(Cli::Gh, &["api", "repos/o/r/pulls"]))
            .await
            .unwrap_err();
        assert!(start.elapsed() >= Duration::from_millis(1250));
        assert_eq!(e.code, "forge_failed");
        assert_eq!(fake.calls().len(), 3);
        let mut write = fake.call(Cli::Gh, &["api", "--method=POST", "repos/o/r/issues"]);
        write.gesture = true;
        fake.forge.run(write).await.unwrap_err();
        let mut implied = fake.call(Cli::Gh, &["api", "repos/o/r/issues", "-Ftitle=x"]);
        implied.gesture = true;
        fake.forge.run(implied).await.unwrap_err();
        let mut said = fake.call(Cli::Gh, &["api", "repos/o/r/issues"]);
        said.intent = Intent::Write;
        fake.forge.run(said).await.unwrap_err();
        assert_eq!(fake.calls().len(), 6, "écritures jamais réessayées");
    }

    /// Un `gh` qui ne finit pas : erreur à 30 s sur l'horloge du test, son créneau reste pris ; quatre
    /// pleins, le cinquième appel est refusé après `ADMISSION_WAIT`. Le processus n'est jamais signalé :
    /// il finit seul (témoin de fin), puis les créneaux reviennent.
    #[tokio::test(start_paused = true)]
    async fn forge_never_killed() {
        let fake = StdArc::new(Fake::new(json!([{
            "args": ["api"], "wait_for": "suite", "stdout": "{}"
        }])));
        let t0 = tokio::time::Instant::now();
        let running: Vec<_> = (0..SLOTS)
            .map(|_| {
                let fake = fake.clone();
                let call = fake.call(Cli::Gh, &["api", "user"]);
                tokio::spawn(async move { fake.forge.run(call).await })
            })
            .collect();
        for r in running {
            let e = r.await.unwrap().unwrap_err();
            assert_eq!(e.code, "forge_offline");
            assert!(e.message.contains("gave up after 30 s"), "{}", e.message);
        }
        let waited = t0.elapsed();
        assert!(
            waited >= CALL_DEADLINE && waited < CALL_DEADLINE + Duration::from_secs(1),
            "{waited:?}"
        );
        assert_eq!(fake.forge.slots.available_permits(), 0, "créneaux gardés");
        let t1 = tokio::time::Instant::now();
        let e = fake
            .forge
            .run(fake.call(Cli::Gh, &["api", "user"]))
            .await
            .unwrap_err();
        assert_eq!(t1.elapsed(), crate::scm::admission::ADMISSION_WAIT);
        assert_eq!(e.code, "forge_offline");
        assert!(e.message.contains("no free forge slot"), "{}", e.message);
        assert!(
            !fake.path("ended.jsonl").exists(),
            "fini avant d'être libéré"
        );
        tokio::time::resume();
        std::fs::write(fake.path("suite"), "").unwrap();
        until("faux finis seuls", || {
            lines(&fake.path("ended.jsonl")).len() == SLOTS
        })
        .await;
        until("créneaux rendus", || {
            fake.forge.slots.available_permits() == SLOTS
        })
        .await;
        assert_eq!(fake.calls().len(), SLOTS, "le cinquième n'est jamais parti");
    }

    /// Dossier courant neutre (`<données>/forge/cwd`), jamais l'emplacement d'un espace ; même placé sous un
    /// dépôt non approuvé, git lancé par le CLI ne le trouve pas (son `core.fsmonitor` ne tourne pas).
    #[cfg(unix)]
    #[tokio::test]
    async fn forge_runs_outside_checkout() {
        use crate::projects::test_git::{isolated_env, repo, sh_git};
        let tmp = tempfile::tempdir().unwrap();
        let repo = repo(tmp.path());
        let witness = tmp.path().join("fsmonitor-lancé");
        let hook = tmp.path().join("fsmonitor.sh");
        std::fs::write(&hook, format!("#!/bin/sh\ntouch '{}'\n", witness.display())).unwrap();
        let mode = <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o755);
        std::fs::set_permissions(&hook, mode).unwrap();
        sh_git(&repo, &["config", "core.fsmonitor", hook.to_str().unwrap()]);
        sh_git(
            &repo,
            &[
                "config",
                "credential.helper",
                &format!("!touch '{}'", witness.display()),
            ],
        );
        let data = repo.join("donnees");
        let mut fake = Fake::with_data(
            json!([{ "args": ["pr"], "git": ["status"], "stdout": "[]" }]),
            Some(data.clone()),
        );
        fake.forge.env.extend(isolated_env(tmp.path()));
        fake.forge
            .run(fake.call(Cli::Gh, &["pr", "list"]))
            .await
            .unwrap();
        let calls = fake.calls();
        let cwd = std::fs::canonicalize(data.join("forge").join("cwd")).unwrap();
        assert_eq!(calls[0]["cwd"], cwd.to_str().unwrap());
        assert_ne!(calls[0]["git_status"], 0, "git a trouvé le dépôt");
        assert!(!witness.exists(), "commande du dépôt lancée");
    }

    /// Tampon partagé pour un abonné `tracing` de test.
    #[derive(Clone, Default)]
    struct Captured(StdArc<StdMutex<Vec<u8>>>);

    impl std::io::Write for Captured {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Un jeton dans le stderr du faux : absent de l'erreur rendue et de `tracing`.
    #[test]
    fn secrets_never_leak() {
        let token = format!("ghp_{}", "A1b2C3d4E5".repeat(4).get(..36).unwrap());
        let fake = Fake::new(json!([{
            "args": ["api"], "exit": 1,
            "stderr": format!("error: HTTP 404 with Authorization: token {token}\n{token}")
        }]));
        let captured = Captured::default();
        let writer = captured.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_writer(move || writer.clone())
            .finish();
        // Abonné de ce seul fil, l'appel tenu dans sa portée (runtime à un fil). L'intérêt du site est
        // global : un test parallèle sans abonné qui l'enregistre en même temps peut le figer à « jamais »
        // juste après un recalcul. Un second essai, le site alors enregistré et l'intérêt recalculé, est
        // vu.
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let muted = || {
            let logged = captured.0.lock().unwrap();
            !String::from_utf8_lossy(&logged).contains("appel d'hébergeur en échec")
        };
        let errors = tracing::subscriber::with_default(subscriber, || {
            let mut errors = Vec::new();
            for _ in 0..2 {
                tracing::callsite::rebuild_interest_cache();
                let call = fake.call(Cli::Gh, &["api", "user"]);
                errors.push(runtime.block_on(fake.forge.run(call)).unwrap_err());
                if !muted() {
                    break;
                }
            }
            errors
        });
        for e in &errors {
            assert!(!e.message.contains(&token), "{}", e.message);
            assert!(!e.message.contains("A1b2C3d4E5"), "{}", e.message);
        }
        let logged = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
        assert!(
            logged.contains("appel d'hébergeur en échec"),
            "abonné muet : {logged}"
        );
        assert!(!logged.contains("A1b2C3d4E5"), "{logged}");
    }

    /// Aucun `gh` dans le `PATH` : `locate` ne trouve rien, un appel rend `forge_cli_missing`.
    #[tokio::test]
    async fn cli_missing_state() {
        let tmp = tempfile::tempdir().unwrap();
        let empty = tmp.path().to_str().unwrap();
        assert_eq!(locate_in("gh", Some(empty), Some(empty)), None);
        let forge = Forge::new(tmp.path().join("forge"));
        let mut c = call(Cli::Gh, "github.com", None, &["api", "user"]);
        c.bin = tmp.path().join("gh");
        let e = forge.run(c).await.unwrap_err();
        assert_eq!(e.code, "forge_cli_missing");
    }

    /// Disjoncteur ouvert sur un refus de quota : l'appel suivant de ce seau ne part pas.
    #[tokio::test]
    async fn rate_limit_trips_breaker() {
        let fake = Fake::new(json!([{
            "args": ["api"], "exit": 1, "stderr": "HTTP 403: API rate limit exceeded"
        }]));
        let e = fake
            .forge
            .run(fake.call(Cli::Gh, &["api", "user"]))
            .await
            .unwrap_err();
        assert_eq!(e.code, "forge_rate_limited");
        let mut upper = fake.call(Cli::Gh, &["api", "user"]);
        upper.host = "GitHub.COM".into();
        let e = fake.forge.run(upper).await.unwrap_err();
        assert_eq!(e.code, "forge_rate_limited");
        assert_eq!(
            fake.calls().len(),
            1,
            "le second n'est pas parti (même hôte, autre casse)"
        );
    }

    /// Un 403 dont `x-ratelimit-remaining` vaut 0 (sans « rate limit » dans le message) ouvre le
    /// disjoncteur ; le suivant ne part pas.
    #[tokio::test]
    async fn exhausted_403_is_rate_limited() {
        let fake = Fake::new(json!([{
            "args": ["api"], "exit": 1, "status": 403, "reason": "Forbidden",
            "headers": [["X-Ratelimit-Remaining", "0"]], "stderr": "gh: Forbidden (HTTP 403)"
        }]));
        let mut call = fake.call(Cli::Gh, &["api", "repos/o/r/pulls"]);
        call.include = true;
        let e = fake.forge.run(call.clone()).await.unwrap_err();
        assert_eq!(e.code, "forge_rate_limited");
        let e = fake.forge.run(call).await.unwrap_err();
        assert_eq!(e.code, "forge_rate_limited");
        assert_eq!(fake.calls().len(), 1, "disjoncteur ouvert");
    }

    /// `glab auth status --all` sort en 1 quand une instance échoue : la liste (JSON) est rendue quand même.
    #[tokio::test]
    async fn hostless_auth_status_ignores_exit() {
        let fake = Fake::new(json!([{
            "cli": "glab", "args": ["auth", "status"], "exit": 1,
            "stdout": "[{\"host\":\"gitlab.com\",\"state\":\"success\",\"user\":\"moi\"}]"
        }]));
        let mut call = fake.call(Cli::Glab, &["auth", "status", "--all", "-F", "json"]);
        call.host = String::new();
        call.repo = None;
        let out = fake.forge.run(call).await.unwrap();
        assert!(out.body.starts_with(b"["));
    }

    /// Erreur réseau : l'hôte recule (un appel de fond ne part plus pendant 60 s, un geste passe) ; le
    /// premier succès le remet en ligne.
    #[tokio::test]
    async fn network_error_backs_off_host() {
        let fake = Fake::new(json!([
            { "args": ["api", "ok"], "stdout": "{}" },
            { "args": ["api"], "exit": 1, "stderr": "dial tcp: lookup api.github.com: no such host" },
        ]));
        let bad = || {
            let mut c = fake.call(Cli::Gh, &["api", "user"]);
            c.intent = Intent::Write;
            c
        };
        let e = fake.forge.run(bad()).await.unwrap_err();
        assert_eq!(e.code, "forge_offline");
        assert!(fake.forge.budget("github.com", |b| b.is_offline()));
        let e = fake.forge.run(bad()).await.unwrap_err();
        assert_eq!(e.code, "forge_offline");
        assert_eq!(fake.calls().len(), 1, "recul : rien lancé");
        let mut gesture = fake.call(Cli::Gh, &["api", "ok"]);
        gesture.gesture = true;
        fake.forge.run(gesture).await.unwrap();
        assert!(
            !fake.forge.budget("github.com", |b| b.is_offline()),
            "en ligne"
        );
        fake.forge.run(bad()).await.unwrap_err();
        fake.forge.advance(60_000);
        fake.forge.run(bad()).await.unwrap_err();
        assert_eq!(
            fake.calls().len(),
            4,
            "60 s plus tard (horloge du test) : relancé"
        );
    }

    /// `refresh_project` et `after_push` posent la demande et rendent aussitôt.
    #[test]
    fn requests_taken_once() {
        let forge = Forge::new(std::env::temp_dir().join("nyris-forge-test"));
        forge.refresh_project("p");
        forge.after_push("q", 7);
        let r = forge.take_requests();
        assert!(r.projects.contains("p"));
        assert_eq!(r.pushed, [("q".to_owned(), 7)]);
        assert!(forge.take_requests().projects.is_empty());
    }
}
