//! Clonage d'un dépôt en nouveau projet.
//!
//! Étapes, noms de repli et phases d'après Orca (MIT, commit `aa011193`,
//! `src/main/ipc/repos/repo-clone-lifecycle.ts`, `repo-clone-progress.ts` et
//! `src/main/git/repositories/cloning/clone-target-check.ts`), code écrit pour Nyris.
//!
//! L'URL peut porter un mot de passe ou un jeton : elle ne va qu'à git, et `redact` passe sur tout message
//! qui sort d'ici. Git, lui, la garde dans `.git/config`.

use std::ffi::OsStr;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf, is_separator};
use std::sync::LazyLock;
use std::time::Duration;

use nyris_protocol::v1;
use regex::Regex;

use super::add::{announce, declare, inspect, known};
use super::discovery::db_err;
use super::git::{self, Mode};
use super::naming::{cut, sanitize};
use super::operations::{self, OpCtx, OpHandle};
use super::{Projects, err, path_key};

/// Dossier où git clone, à côté de la cible : son nom unique prouve qu'il est à nous.
const STAGING: &str = ".nyris-clone-";
/// `<nom>`, puis `<nom>-2` à `<nom>-21`.
const MAX_TRIES: u32 = 21;
/// Essais d'un déplacement ou d'une suppression qu'un autre programme bloque un instant (antivirus de
/// Windows).
const MOVE_TRIES: u32 = 5;
const MOVE_PAUSE: Duration = Duration::from_millis(300);
/// Taille d'un message d'erreur, sous la limite où `operations` le couperait n'importe où.
const MAX_MESSAGE: usize = 4000;

/// Demande vérifiée. Sans `Debug` : `url` peut porter un secret.
struct Asked {
    url: String,
    parent: PathBuf,
    name: String,
}

/// Où va un clonage.
enum Place {
    /// Projet déjà cloné de la même adresse, et son dossier.
    Known(String, PathBuf),
    /// Clone de la même adresse, non déclaré (arrêt entre le déplacement et la déclaration, clonage
    /// concurrent) : déclaré tel quel.
    Cloned(PathBuf),
    /// Absent, ou dossier vide.
    Free(PathBuf),
}

/// `ProjectClone` : refus immédiats, puis le plan (`dry_run`, qui n'écrit rien) ou l'opération. Un projet
/// déjà cloné là passe aussi par une opération, finie aussitôt.
pub(crate) async fn start(
    ctx: &OpCtx,
    req: v1::ProjectClone,
) -> Result<v1::response::Result, v1::Error> {
    let asked = check(&req)?;
    let place = place(&ctx.projects, &asked.url, &asked.parent, &asked.name).await?;
    let (Place::Known(_, path) | Place::Cloned(path) | Place::Free(path)) = &place;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if req.dry_run {
        return Ok(v1::response::Result::ClonePlan(v1::ClonePlan {
            name: name.into(),
            path: path.display().to_string(),
        }));
    }
    let op = operations::start(
        &ctx.projects,
        v1::Operation {
            kind: "clone".into(),
            label: name.into(),
            ..Default::default()
        },
    )?;
    let started = v1::OperationStarted {
        op_id: op.op_id.clone(),
    };
    let ctx = ctx.clone();
    // La requête ne tient pas la barrière d'écriture (ni git sous elle) : la tâche la prend pour chaque
    // écriture (`adopt`).
    tokio::spawn(async move {
        let outcome = match place {
            Place::Known(id, _) => Ok(id),
            Place::Cloned(target) => adopt(&ctx, &target).await,
            Place::Free(target) => clone(&ctx, &op, &asked, &target).await,
        };
        if let Err(e) = &outcome {
            tracing::warn!(op = %op.op_id, code = %e.code, "clonage : {}", e.message);
        }
        op.done(outcome.map(|project_id| v1::OperationResult {
            project_id,
            ..Default::default()
        }));
    });
    Ok(v1::response::Result::OperationStarted(started))
}

/// Vérifie la demande. Aucun message ne reprend un champ qui pourrait porter l'URL.
fn check(req: &v1::ProjectClone) -> Result<Asked, v1::Error> {
    let url = req.url.trim();
    check_url(url)?;
    let name = match req.name.trim() {
        "" => name_from_url(url)
            .ok_or_else(|| err("invalid_name", "the URL gives no folder name, choose one"))?,
        name => name.to_owned(),
    };
    let mut parts = Path::new(&name).components();
    let single = matches!(parts.next(), Some(Component::Normal(p)) if p == name.as_str());
    let forbidden = |c| c == '\\' || (cfg!(windows) && r#"<>:"|?*"#.contains(c));
    if !single || parts.next().is_some() || name.contains(forbidden) {
        return Err(err("invalid_name", "invalid folder name"));
    }
    let parent = PathBuf::from(&req.parent);
    // `..` : sous un dossier absent, `path_key` ne le résoudrait pas, et un chemin déclaré passerait pour libre.
    if !parent.is_absolute() || parent.components().any(|c| c == Component::ParentDir) {
        let message = "the parent folder must be an absolute path, without ..";
        return Err(err("invalid_parent", message));
    }
    // Absent, il sera créé dans son plus proche ancêtre, qui doit être un dossier.
    let nearest = parent.ancestors().find_map(|dir| match dir.metadata() {
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        found => Some((dir, found)),
    });
    match nearest {
        Some((_, Ok(meta))) if meta.is_dir() => {}
        Some((dir, Err(e))) => return Err(bad_parent(dir, &e)),
        _ => {
            let e = std::io::Error::from(ErrorKind::NotADirectory);
            return Err(bad_parent(nearest.map_or(&parent, |(dir, _)| dir), &e));
        }
    }
    Ok(Asked {
        url: url.into(),
        parent,
        name,
    })
}

fn bad_parent(dir: &Path, e: &std::io::Error) -> v1::Error {
    err("invalid_parent", format!("{}: {e}", dir.display()))
}

/// Adresse que git ne lira ni comme une option ni comme une commande : un des `git::TRANSPORTS`,
/// `[utilisateur@]hôte:chemin`, ou un chemin local absolu.
fn check_url(url: &str) -> Result<(), v1::Error> {
    if url.is_empty() || url.starts_with('-') || url.contains(char::is_control) {
        return Err(err("invalid_url", "not a repository URL"));
    }
    if Path::new(url).is_absolute() {
        return Ok(());
    }
    // `<assistant>::<adresse>`, lu avant tout le reste par git.
    let helper = url.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || "+-.".contains(c));
    let scheme = url.split_once("://").map(|(scheme, _)| scheme);
    let allowed = |scheme| git::TRANSPORTS.split(':').any(|t| t == scheme);
    if helper.starts_with("::") || scheme.is_some_and(|s| !allowed(s)) {
        return Err(err(
            "transport_not_allowed",
            "only https, http, ssh, git, file and host:path addresses can be cloned",
        ));
    }
    let scp = |url: &str| {
        let host = url.find(':').filter(|at| *at > 0);
        host.is_some_and(|at| url.find('/').is_none_or(|slash| at < slash))
    };
    if scheme.is_none() && !scp(url) {
        let message = "neither a URL, nor host:path, nor an absolute path";
        return Err(err("invalid_url", message));
    }
    Ok(())
}

/// Dépôt sur ce disque : pas d'hôte, et un `@` n'y sépare rien.
fn local(url: &str) -> bool {
    url.starts_with("file://") || Path::new(url).is_absolute()
}

/// Hôte (vide : dépôt local) et chemin de `url`, sans identifiants ni paramètres. En cas de doute (mot de
/// passe mal encodé ou à moitié tapé), le chemin est vide : il pourrait porter le secret.
fn locate(url: &str) -> (&str, &str) {
    let rest = url.split_once("://").map(|(_, rest)| rest);
    if local(url) {
        return ("", rest.unwrap_or(url));
    }
    let separators: &[char] = if rest.is_some() { &['/'] } else { &['/', ':'] };
    let end = rest.unwrap_or(url);
    let end = end.split(['?', '#']).next().unwrap_or_default();
    let end = end.rsplit_once('@').map_or(end, |(_, end)| end);
    // Entre crochets, une adresse IPv6 porte des `:`.
    let bracket = end.starts_with('[').then(|| end.find(']')).flatten();
    let from = bracket.unwrap_or(0);
    let Some(at) = end[from..].find(separators).map(|at| from + at) else {
        return (end, "");
    };
    let (host, path) = (&end[..at], &end[at + 1..]);
    match host[from..].split_once(':') {
        Some((_, port)) if !port.bytes().all(|b| b.is_ascii_digit()) => (host, ""),
        _ => (host, path),
    }
}

/// `path` sans `/`, `.git` ni `/.git` à la fin.
fn repo_path(path: &str) -> &str {
    let path = path.trim_end_matches(is_separator);
    let path = path.strip_suffix(".git").unwrap_or(path);
    path.trim_end_matches(is_separator)
}

/// Dossier proposé : dernier segment du chemin, nettoyé.
pub(crate) fn name_from_url(url: &str) -> Option<String> {
    let name = repo_path(locate(url).1).rsplit(is_separator).next()?;
    let name = sanitize(name, cfg!(windows));
    Some(cut(&name).to_owned()).filter(|name| !name.is_empty())
}

/// Ce qui désigne un dépôt, quels que soient le transport et les identifiants.
fn origin_key(url: &str) -> (String, &str) {
    let (host, path) = locate(url);
    let path = repo_path(path).trim_start_matches(is_separator);
    (host.to_lowercase(), path)
}

/// Dossier de la suite `<nom>`, `<nom>-2`… déjà cloné de `url` : déclaré d'abord, sinon non déclaré ; sinon
/// le premier libre. Un chemin déclaré par un autre projet est pris, même absent du disque : le dépôt cloné
/// y hériterait de ses réglages et de la confiance donnée à ses scripts. Un dossier plein d'un autre dépôt
/// aussi.
async fn place(
    projects: &Projects,
    url: &str,
    parent: &Path,
    name: &str,
) -> Result<Place, v1::Error> {
    let candidates = (1..=MAX_TRIES).map(|n| match n {
        1 => parent.join(name),
        n => parent.join(format!("{name}-{n}")),
    });
    let mut undeclared = Vec::new();
    for path in candidates {
        let declared = known(&projects.db(), &[path_key(&path)]).map_err(db_err)?;
        match declared {
            Some(id) if cloned_from(&path, url).await => return Ok(Place::Known(id, path)),
            Some(_) => {}
            None => undeclared.push(path),
        }
    }
    // Un vrai dossier seulement : un lien (vers un clone de la même adresse ailleurs) n'est jamais
    // déclaré à travers lui, comme `detect` (app) refuse tout lien.
    let real_dir = |path: &&PathBuf| path.symlink_metadata().is_ok_and(|m| m.is_dir());
    for path in undeclared
        .iter()
        .filter(real_dir)
        .filter(|path| !is_free(path))
    {
        if cloned_from(path, url).await {
            return Ok(Place::Cloned(path.clone()));
        }
    }
    if let Some(path) = undeclared.into_iter().find(|path| is_free(path)) {
        return Ok(Place::Free(path));
    }
    let message = format!("no free folder for {name} in {}", parent.display());
    Err(err("target_not_empty", message))
}

/// Absent, ou dossier vide. Un lien, même cassé, ou un dossier illisible occupe la place.
fn is_free(path: &Path) -> bool {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_dir() => {
            std::fs::read_dir(path).is_ok_and(|mut entries| entries.next().is_none())
        }
        Ok(_) => false,
        Err(e) => e.kind() == ErrorKind::NotFound,
    }
}

/// `path` est la racine d'un dépôt dont l'`origin` est `url`.
async fn cloned_from(path: &Path, url: &str) -> bool {
    let root = git::toplevel(path).await;
    if !root.is_ok_and(|root| path_key(&root) == path_key(path)) {
        return false;
    }
    let args = ["config", "--local", "--get", "remote.origin.url"];
    let origin = git::git(path, &args, &[], Mode::Read).await;
    origin.is_ok_and(|origin| origin_key(origin.trim_end()) == origin_key(url))
}

/// Clone puis déclare ; rend l'identifiant du projet. Rien ne reste d'un échec ou d'une annulation, sauf un
/// clone complet que `settle` n'a pas pu déclarer.
async fn clone(
    ctx: &OpCtx,
    op: &OpHandle,
    asked: &Asked,
    target: &Path,
) -> Result<String, v1::Error> {
    op.progress("Connexion", None, "");
    op.check()?;
    let made = Made::create(&asked.parent)?;
    let staging = made.staging().to_owned();
    let outcome = async {
        let on_line = |line: &str| {
            if let Some((phase, percent)) = parse_progress(line) {
                op.progress(&phase, Some(percent), "");
            }
        };
        let args = ["clone", "--progress"];
        let operands = [OsStr::new(&asked.url), staging.as_os_str()];
        // Lancé dans le dossier provisoire : depuis le parent, le verrou d'écriture ferait passer un seul
        // clonage à la fois.
        let git = git::git_progress(&staging, &args, &operands, on_line);
        op.or_cancelled(git).await??;
        settle(ctx, op, asked, &staging).await
    }
    .await;
    // Déplacé, il ne reste rien à retirer, et le parent n'est plus vide.
    made.remove().await;
    outcome.map_err(|e| {
        let text = message(&e.message, &asked.url);
        // Le dossier provisoire ne dirait rien à personne.
        let (staging, target) = (staging.to_string_lossy(), target.to_string_lossy());
        // Git pour Windows écrit `C:/…`.
        let text = text.replace(&*staging, &target);
        let text = text.replace(&staging.replace('\\', "/"), &target);
        err(&e.code, tail(&text))
    })
}

/// Met le clone à sa place et le déclare. La barrière d'écriture n'est tenue que pour la transaction
/// (contrat d'`OpCtx`) : `place`, le déplacement, la git de `inspect` et la relecture qui suit tournent hors
/// d'elle, comme la veille. Après le déplacement, plus d'annulation, et un échec garde le clone, à sa
/// place, non déclaré (un arrêt du démon entre le déplacement et la transaction aussi).
async fn settle(
    ctx: &OpCtx,
    op: &OpHandle,
    asked: &Asked,
    staging: &Path,
) -> Result<String, v1::Error> {
    let mut tries = 1;
    let target = loop {
        op.check()?;
        // De nouveau : la cible a pu être prise, ou le même dépôt cloné, entre-temps. `rename` tranche :
        // il échoue sur un dossier non vide.
        let target = match place(&ctx.projects, &asked.url, &asked.parent, &asked.name).await? {
            Place::Known(id, _) => return Ok(id),
            // Un clonage concurrent l'a mis là : le nôtre, provisoire, est retiré.
            Place::Cloned(target) => return adopt(ctx, &target).await,
            Place::Free(target) => target,
        };
        match move_dir(staging, &target, cfg!(windows)) {
            Ok(()) => break target,
            Err(_) if !is_free(&target) => {}
            Err(_) if tries < MOVE_TRIES => {
                tries += 1;
                tokio::time::sleep(MOVE_PAUSE).await;
            }
            Err(e) => {
                let message = format!("cannot move the clone to {}: {e}", target.display());
                return Err(err("io", message));
            }
        }
    };
    adopt(ctx, &target).await
}

/// Déclare le clone `target` : `inspect` hors de la barrière d'écriture, la transaction sous elle. Déjà
/// déclaré entre-temps (clonage concurrent) : ce projet.
async fn adopt(ctx: &OpCtx, target: &Path) -> Result<String, v1::Error> {
    let not_added = |e: v1::Error| {
        let message = format!("cloned into {}, not added: {}", target.display(), e.message);
        err(&e.code, message)
    };
    let found = inspect(target, false).await.map_err(not_added)?;
    let written = {
        let _gate = ctx.writes.enter().await.map_err(not_added)?;
        declare(&ctx.projects, &found, "cloned").map_err(not_added)?
    };
    Ok(announce(&ctx.projects, written).await.id)
}

/// Déplace le dossier `from` vers `to`, absent ou vide. `remove_first` : Windows ne remplace pas un dossier ;
/// retiré d'abord, il est remis si le déplacement échoue.
fn move_dir(from: &Path, to: &Path, remove_first: bool) -> std::io::Result<()> {
    // Ne retire qu'un dossier vide.
    let removed = remove_first && std::fs::remove_dir(to).is_ok();
    let moved = std::fs::rename(from, to);
    if removed && moved.is_err() {
        let _ = std::fs::create_dir(to);
    }
    moved
}

/// Dossiers créés pour un clonage : les parents absents, puis le dossier provisoire.
struct Made(Vec<PathBuf>);

impl Made {
    fn create(parent: &Path) -> Result<Made, v1::Error> {
        let staging = parent.join(format!("{STAGING}{}", uuid::Uuid::now_v7()));
        let missing = parent.ancestors().take_while(|dir| !dir.exists());
        let mut dirs: Vec<PathBuf> = missing.map(Path::to_path_buf).collect();
        dirs.reverse();
        let mut made = Vec::new();
        for dir in dirs {
            match std::fs::create_dir(&dir) {
                Ok(()) => made.push(dir),
                // Créé par un autre depuis : à lui.
                Err(e) if e.kind() == ErrorKind::AlreadyExists && dir.is_dir() => {}
                Err(e) => {
                    remove_empty(&made);
                    return Err(bad_parent(parent, &e));
                }
            }
        }
        // Jamais un dossier qui existait : seul celui-ci est retiré avec son contenu.
        if let Err(e) = std::fs::create_dir(&staging) {
            remove_empty(&made);
            return Err(bad_parent(parent, &e));
        }
        made.push(staging);
        Ok(Made(made))
    }

    fn staging(&self) -> &Path {
        self.0.last().expect("dossier provisoire créé")
    }

    /// Retire le dossier provisoire, une fois git mort, puis les parents restés vides.
    async fn remove(self) {
        drop(git::write_lock(self.staging()).await);
        let removed = tokio::task::spawn_blocking(move || {
            let staging = self.staging();
            for n in 1..=MOVE_TRIES {
                match std::fs::remove_dir_all(staging) {
                    Err(e) if e.kind() == ErrorKind::NotFound => break,
                    Err(_) if n < MOVE_TRIES => std::thread::sleep(MOVE_PAUSE),
                    Err(e) => tracing::warn!("{} non retiré : {e}", staging.display()),
                    Ok(()) => break,
                }
            }
            remove_empty(&self.0);
        });
        let _ = removed.await;
    }
}

/// Retire `dirs`, du plus profond au moins profond, tant qu'ils sont vides.
fn remove_empty(dirs: &[PathBuf]) {
    for dir in dirs.iter().rev() {
        let _ = std::fs::remove_dir(dir);
    }
}

/// Phase et pourcentage d'une ligne de `git clone --progress`.
pub(crate) fn parse_progress(line: &str) -> Option<(String, u32)> {
    let line = line.strip_prefix("remote: ").unwrap_or(line);
    let (what, rest) = line.split_once(':')?;
    let phase = match what {
        "Counting objects" => "Comptage",
        "Compressing objects" => "Compression",
        "Receiving objects" => "Réception",
        "Resolving deltas" => "Résolution",
        "Updating files" => "Extraction",
        "Filtering content" => "Filtrage",
        _ => return None,
    };
    let percent: u32 = rest.split_once('%')?.0.trim().parse().ok()?;
    Some((phase.into(), percent.min(100)))
}

/// Ce que `text`, erreur ou stderr de git, dit de l'échec : sans la progression ni les identifiants.
fn message(text: &str, url: &str) -> String {
    let lines = text.split(['\r', '\n']).map(str::trim_end);
    let lines = lines.filter(|line| {
        !line.is_empty() && !line.starts_with("Cloning into ") && parse_progress(line).is_none()
    });
    redact(&lines.collect::<Vec<_>>().join("\n"), url)
}

/// `text` sans les identifiants ni les paramètres de `url`, ni ceux d'une autre adresse (réécrite par
/// `insteadOf`). Motifs et secrets sont cherchés dans `text` tel quel, puis leur union masquée d'un coup :
/// l'un ne peut pas cacher l'autre.
fn redact(text: &str, url: &str) -> String {
    // Le groupe `s` est masqué.
    static RULES: LazyLock<[Regex; 3]> = LazyLock::new(|| {
        let re = |pattern| Regex::new(pattern).expect("motif constant");
        [
            // Un nom seul peut être un jeton.
            re(r#"https?://(?<s>[^\s'"]*)@"#),
            // `nom:secret@`, avec ou sans schéma ; pas `git@hôte:`.
            re(r#"(?<s>[^\s'"/:]+:[^\s'"/][^\s'"]*)@"#),
            re(r#"https?://[^\s'"?]*\?(?<s>[^\s'"]*)"#),
        ]
    });
    let mut spans: Vec<(usize, usize)> = RULES
        .iter()
        .flat_map(|rule| rule.captures_iter(text))
        .filter_map(|c| c.name("s").map(|s| (s.start(), s.end())))
        .collect();
    let mut find = |needle: &str, after: &str| {
        let found = text
            .match_indices(needle)
            .map(|(at, _)| (at, at + needle.len()));
        let found = found.filter(|&(_, end)| text[end..].starts_with(after));
        spans.extend(found);
    };
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let credentials = rest.rsplit_once('@').filter(|_| !local(url));
    // Paramètres et fragment de l'adresse donnée, même là où un motif s'arrête trop tôt (`'` dans le mot de
    // passe). Comptés aussi depuis le début : un `@` dans les paramètres trompe `rsplit_once` ; trop masquer
    // ne coûte rien.
    if !local(url) {
        let address = credentials.map_or(rest, |(_, address)| address);
        for (part, mark) in [address, rest]
            .into_iter()
            .flat_map(|part| [(part, '?'), (part, '#')])
        {
            if let Some((_, tail)) = part.split_once(mark).filter(|(_, tail)| !tail.is_empty()) {
                find(tail, "");
            }
        }
    }
    if let Some((userinfo, _)) = credentials {
        let (user, password) = match userinfo.split_once(':') {
            Some((user, password)) => (user, Some(password)),
            None => (userinfo, None),
        };
        let http = url.starts_with("http");
        // Tel que donné, devant `@` : un secret mal encodé peut porter ce qui borne les motifs.
        if password.is_some() || http {
            find(userinfo, "@");
            if let Some(password) = password {
                find(password, "@");
            }
        }
        // Répétés seuls, tels quels ou décodés : le mot de passe, et le nom d'une adresse http(s) (un jeton,
        // même suivi d'un mot de passe factice). ponytail: moins de 4 octets n'est pas masqué seul, cela
        // effacerait n'importe quelles lettres du message.
        let secrets = [password, http.then_some(user)].into_iter().flatten();
        for secret in secrets.flat_map(|secret| [secret.to_owned(), percent_decode(secret)]) {
            if secret.len() >= 4 {
                find(&secret, "");
            }
        }
    }
    spans.retain(|(start, end)| start < end);
    spans.sort_unstable();
    let mut union: Vec<(usize, usize)> = Vec::new();
    for (start, end) in spans {
        match union.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => union.push((start, end)),
        }
    }
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (start, end) in union {
        out.push_str(&text[at..start]);
        out.push_str("***");
        at = end;
    }
    out.push_str(&text[at..]);
    out
}

/// `%XX` décodés ; le reste tel quel.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        // `from_str_radix` accepterait un `+` en tête.
        let hex = bytes
            .get(at + 1..at + 3)
            .filter(|h| h.iter().all(u8::is_ascii_hexdigit))
            .and_then(|h| std::str::from_utf8(h).ok());
        match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(byte) if bytes[at] == b'%' => {
                out.push(byte);
                at += 3;
            }
            _ => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Fin de `text`, `MAX_MESSAGE` octets au plus, coupée entre deux mots : jamais dans une URL.
fn tail(text: &str) -> &str {
    if text.len() <= MAX_MESSAGE {
        return text;
    }
    let end = &text[text.ceil_char_boundary(text.len() - MAX_MESSAGE)..];
    end.split_once(char::is_whitespace)
        .map_or("", |(_, end)| end)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::sync::broadcast::Receiver;

    use super::*;
    use crate::projects::create::tests::ctx;
    use crate::projects::git::set_env;
    use crate::projects::test_git::{isolated_env, repo, sh_git};
    use crate::projects::tests::projects_in;

    /// Dépôt `<dir>/repo` à cloner, contexte neuf et git isolé.
    fn bench(dir: &Path) -> (String, OpCtx) {
        let source = repo(dir);
        set_env(isolated_env(dir));
        (file_url(&source), ctx(&projects_in(dir), dir))
    }

    fn file_url(path: &Path) -> String {
        let path = path.to_str().unwrap().replace('\\', "/");
        format!("file:///{}", path.trim_start_matches('/'))
    }

    fn ask(url: &str, parent: &Path, name: &str) -> v1::ProjectClone {
        v1::ProjectClone {
            url: url.into(),
            parent: parent.to_str().unwrap().into(),
            name: name.into(),
            dry_run: false,
        }
    }

    async fn begin(ctx: &OpCtx, req: v1::ProjectClone) -> Result<String, v1::Error> {
        match start(ctx, req).await? {
            v1::response::Result::OperationStarted(s) => Ok(s.op_id),
            other => panic!("{other:?}"),
        }
    }

    /// Nom et chemin proposés à blanc.
    async fn dry(ctx: &OpCtx, req: v1::ProjectClone) -> v1::ClonePlan {
        let req = v1::ProjectClone {
            dry_run: true,
            ..req
        };
        match start(ctx, req).await.unwrap() {
            v1::response::Result::ClonePlan(p) => p,
            other => panic!("{other:?}"),
        }
    }

    /// Phases annoncées et issue de l'opération.
    async fn ended(
        events: &mut Receiver<v1::Event>,
    ) -> (Vec<String>, Result<v1::OperationResult, v1::Error>) {
        let mut phases: Vec<String> = Vec::new();
        let done = async {
            loop {
                match events.recv().await.unwrap().kind {
                    Some(v1::event::Kind::OperationProgress(p)) => {
                        assert_eq!(p.message, "");
                        if phases.last() != Some(&p.phase) {
                            phases.push(p.phase);
                        }
                    }
                    Some(v1::event::Kind::OperationDone(d)) => return d.outcome.unwrap(),
                    _ => {}
                }
            }
        };
        let done = tokio::time::timeout(Duration::from_secs(30), done).await;
        let outcome = match done.expect("clonage jamais fini") {
            v1::operation_done::Outcome::Result(r) => Ok(r),
            v1::operation_done::Outcome::Error(e) => Err(e),
        };
        (phases, outcome)
    }

    async fn cloned(ctx: &OpCtx, req: v1::ProjectClone) -> Result<String, v1::Error> {
        let mut events = ctx.projects.events();
        begin(ctx, req).await.unwrap();
        ended(&mut events).await.1.map(|r| r.project_id)
    }

    fn path_of(ctx: &OpCtx, project: &str) -> PathBuf {
        let rows = ctx.projects.db().checkouts().unwrap();
        let row = rows.into_iter().find(|c| c.project_id == project).unwrap();
        assert_eq!(row.setup_method, "cloned");
        row.path.into()
    }

    fn names(dir: &Path) -> Vec<String> {
        let entries = std::fs::read_dir(dir).unwrap();
        let mut names: Vec<_> = entries
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    /// Pose un faux `git` : `body` pour le clonage (`REAL` : le vrai git, `URL`, `DEST`), le reste au vrai
    /// git.
    #[cfg(unix)]
    fn fake_clone(dir: &Path, body: &str) {
        use std::os::unix::fs::PermissionsExt;
        let out = std::process::Command::new("sh")
            .args(["-c", "command -v git"])
            .output()
            .unwrap();
        let real = String::from_utf8(out.stdout).unwrap();
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let body = body
            .replace("URL", "$4")
            .replace("DEST", "$5")
            .replace("REAL", real.trim());
        let text = format!(
            "#!/bin/sh\nif [ \"$1\" != clone ]; then exec '{}' \"$@\"; fi\n{body}\n",
            real.trim()
        );
        std::fs::write(bin.join("git"), text).unwrap();
        let rights = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(bin.join("git"), rights).unwrap();
        let mut env = isolated_env(dir);
        let path = std::env::var("PATH").unwrap();
        env.push(("PATH".into(), format!("{}:{path}", bin.display())));
        set_env(env);
    }

    #[test]
    fn name_from_url_cases() {
        for (url, name) in [
            ("https://x/org/repo.git", Some("repo")),
            ("git@github.com:org/My Repo.git", Some("My-Repo")),
            ("file:///tmp/a/", Some("a")),
            ("", None),
            ("https://x/org/repo.git/", Some("repo")),
            ("https://x/org/repo/.git", Some("repo")),
            ("https://x/.git", None),
            ("https://x/", None),
            ("ssh://git@x:2222/org/repo", Some("repo")),
            ("ssh://git@[::1]:22/repo", Some("repo")),
            ("[::1]:org/repo", Some("repo")),
            ("x:repo", Some("repo")),
            ("file:///tmp/a@b/c@d", Some("c-d")),
            // Jamais un morceau de mot de passe ou de jeton.
            ("https://user:sec", None),
            ("https://user:se/cret", None),
            ("https://user:se/cret@x", None),
            ("https://user:se/cret@x/repo", Some("repo")),
            ("https://user:se?cret@x/repo", None),
            ("https://user:sec@x", None),
            ("user:sec@x", None),
            ("user:sec@x/repo", Some("repo")),
            ("https://x/repo?access_token=sec", Some("repo")),
            ("https://x/repo.git#sec", Some("repo")),
        ] {
            assert_eq!(name_from_url(url).as_deref(), name, "{url}");
        }
        let long = name_from_url(&format!("https://x/{}", "a".repeat(400)));
        assert!(long.unwrap().len() <= 200);
        #[cfg(unix)]
        assert_eq!(name_from_url("/srv/git/repo.git").as_deref(), Some("repo"));
        #[cfg(windows)]
        assert_eq!(name_from_url(r"C:\git\repo.git").as_deref(), Some("repo"));
    }

    #[test]
    fn progress_lines() {
        for (line, parsed) in [
            (
                "Receiving objects:  42% (42/100), 3 MiB",
                Some(("Réception", 42)),
            ),
            (
                "Resolving deltas: 100% (3/3), done.",
                Some(("Résolution", 100)),
            ),
            (
                "remote: Counting objects:   5% (1/20)        ",
                Some(("Comptage", 5)),
            ),
            (
                "remote: Compressing objects:  50% (1/2)",
                Some(("Compression", 50)),
            ),
            ("Updating files:   7% (7/100)", Some(("Extraction", 7))),
            ("Receiving objects: 999% (1/1)", Some(("Réception", 100))),
            ("remote: Enumerating objects: 302, done.", None),
            ("Cloning into 'x'...", None),
            ("fatal: Receiving objects: 4%", None),
            ("", None),
        ] {
            let parsed = parsed.map(|(phase, n)| (phase.to_owned(), n));
            assert_eq!(parse_progress(line), parsed, "{line}");
        }
    }

    /// Ce qui lancerait une commande, serait lu comme option ou n'est pas une adresse.
    #[test]
    fn unsafe_urls_are_refused() {
        for (url, code) in [
            ("", "invalid_url"),
            ("-uecho", "invalid_url"),
            ("--upload-pack=touch x", "invalid_url"),
            ("https://h/r\nhost=x", "invalid_url"),
            ("repo", "invalid_url"),
            ("../repo", "invalid_url"),
            ("TOKEN@h/r", "invalid_url"),
            (":r", "invalid_url"),
            ("ext::sh -c s3cret", "transport_not_allowed"),
            ("fd::17", "transport_not_allowed"),
            ("https::https://h/r", "transport_not_allowed"),
            ("::x", "transport_not_allowed"),
            ("ftp://u:s3cret@h/r", "transport_not_allowed"),
            ("s3cret://h/r", "transport_not_allowed"),
            ("git+ssh://h/r", "transport_not_allowed"),
        ] {
            let e = check_url(url).unwrap_err();
            assert_eq!(e.code, code, "{url}");
            assert!(!e.message.contains("s3cret"), "{}", e.message);
        }
        for url in [
            "https://h/r",
            "http://h/r",
            "ssh://git@h/r",
            "git://h/r",
            "file:///r",
            "git@h:org/r",
            "h:r",
            "[::1]:r",
            std::env::temp_dir().to_str().unwrap(),
        ] {
            assert!(check_url(url).is_ok(), "{url}");
        }
    }

    #[test]
    fn origins_are_compared_without_credentials() {
        let same = [
            "https://github.com/org/repo",
            "https://user:pw@GitHub.com/org/repo.git",
            "https://github.com/org/repo/?access_token=X",
            "git@github.com:org/repo.git",
            "ssh://git@github.com/org/repo",
        ];
        for url in same {
            assert!(origin_key(url) == origin_key(same[0]), "{url}");
        }
        for other in [
            "https://github.com/org/autre",
            "https://gitlab.com/org/repo",
            "https://github.com:8443/org/repo",
            "file:///org/repo",
        ] {
            assert!(origin_key(other) != origin_key(same[0]), "{other}");
        }
    }

    #[test]
    fn percent_decoding() {
        assert_eq!(percent_decode("p%40w%2Fx%+1%4%zz%"), "p@w/x%+1%4%zz%");
        assert_eq!(percent_decode("%C3%A9"), "é");
    }

    #[test]
    fn redacts_credentials() {
        let none = "https://h/r";
        for (url, text, want) in [
            (
                "https://user:s3cret@h/r",
                "fatal: unable to access 'https://user:s3cret@h/r/': 403",
                "fatal: unable to access 'https://***@h/r/': 403",
            ),
            (
                "https://TOKEN@h/r",
                "could not read Password for 'https://TOKEN@h': no",
                "could not read Password for 'https://***@h': no",
            ),
            // Répété seul par le serveur.
            (
                "https://user:s3cret@h/r",
                "remote: mot de passe s3cret refusé",
                "remote: mot de passe *** refusé",
            ),
            // Encodé dans l'URL, répété décodé.
            (
                "https://user:p%40ssw0rd@h/r",
                "remote: p@ssw0rd refusé",
                "remote: *** refusé",
            ),
            // Jeton donné comme nom seul, répété seul.
            (
                "https://ghp_T0KEN@h/r",
                "remote: jeton ghp_T0KEN révoqué",
                "remote: jeton *** révoqué",
            ),
            // Mot de passe qui est un mot des motifs : masqué après eux, il ne les empêche pas de jouer.
            (
                "https://u:https@h/r?token=x",
                "'https://u:https@h/r?token=x/'",
                "'***://***@h/r?***'",
            ),
            // `'` dans le mot de passe : le motif des paramètres s'arrête avant eux.
            (
                "https://u:p/a'ss@h/r?access_token=X",
                "fatal: unable to access 'https://u:p/a'ss@h/r?access_token=X/': 403",
                "fatal: unable to access 'https://***@h/r?***/': 403",
            ),
            // `@` dans le fragment ou les paramètres : pris à tort pour la fin des identifiants.
            (
                "https://h/r#a@SECRET",
                "fatal: unable to access 'https://h/r#a@SECRET/': 403",
                "fatal: unable to access 'https://***/': 403",
            ),
            (
                "https://u:p@h/r?email=o'x@corp.com&access_token=SECRET",
                "fatal: unable to access 'https://u:p@h/r?email=o'x@corp.com&access_token=SECRET/': 403",
                "fatal: unable to access 'https://***/': 403",
            ),
            // Jeton en nom, avec un mot de passe factice ou vide.
            (
                "https://ghp_T0KEN:x-oauth-basic@h/r",
                "remote: ghp_T0KEN refusé, 'https://ghp_T0KEN:x-oauth-basic@h/r/'",
                "remote: *** refusé, 'https://***@h/r/'",
            ),
            (
                "https://ghp_T0KEN:@h/r",
                "remote: ghp_T0KEN refusé, 'https://ghp_T0KEN:@h/r/'",
                "remote: *** refusé, 'https://***@h/r/'",
            ),
            // `:` et `@` dans le mot de passe, répété seul : un motif n'en masque pas qu'une partie.
            (
                "https://u:pa:ss@w0rd@h/r",
                "remote: pa:ss@w0rd refusé",
                "remote: *** refusé",
            ),
            // Git ajoute un `/` à l'URL.
            (
                "http://h/r?access_token=X",
                "unable to access 'http://h/r?access_token=X/': no",
                "unable to access 'http://h/r?***': no",
            ),
            // Mal encodé, coupé par git ou par `ssh`.
            (
                "https://u:p a'ss@h/r",
                "'https://u:p a'ss@h/r'",
                "'https://***@h/r'",
            ),
            (
                "u:p/w@h/r",
                "fatal: 'p/w@h/r' does not appear",
                "fatal: '***@h/r' does not appear",
            ),
            (
                "ssh://u:p%40w@h/r",
                "u:p@w@h: Permission denied",
                "***@h: Permission denied",
            ),
            // Ajoutés par la configuration (`insteadOf`).
            (
                none,
                "a https://T@h/r?k=v\nssh://u:p@h/r b",
                "a https://***@h/r?***\nssh://***@h/r b",
            ),
            (
                "git@h:o/r",
                "git@h: Permission denied (publickey).",
                "git@h: Permission denied (publickey).",
            ),
            (
                "file:///a@b/r",
                "fatal: '/a@b/r' does not exist",
                "fatal: '/a@b/r' does not exist",
            ),
        ] {
            assert_eq!(redact(text, url), want, "{url}");
        }
    }

    /// Trop long pour une opération (`MAX_MESSAGE`) : coupé entre deux mots, jamais dans une URL.
    #[test]
    fn long_messages_are_cut_between_words() {
        let line = "remote: refusé pour https://h/un/chemin\n";
        let text = line.repeat(300);
        let got = tail(&text);
        assert!(got.len() <= 4096 && got.len() > 3000, "{}", got.len());
        let whole = ["remote:", "refusé", "pour", "https://h/un/chemin"];
        assert!(whole.contains(&got.split_whitespace().next().unwrap()));
        assert_eq!(tail("court"), "court");
        assert_eq!(tail(&"é".repeat(5000)), "");
    }

    #[tokio::test]
    async fn target_suggestions() {
        let dir = tempfile::tempdir().unwrap();
        let (url, ctx) = bench(dir.path());
        let parent = dir.path().join("p");
        let pick = async || match place(&ctx.projects, &url, &parent, "repo").await {
            Ok(Place::Free(path)) => Ok(path.file_name().unwrap().to_str().unwrap().to_owned()),
            Ok(Place::Known(..) | Place::Cloned(_)) => panic!("rien n'est cloné"),
            Err(e) => Err(e.code),
        };
        assert_eq!(pick().await.unwrap(), "repo", "parent absent");
        std::fs::create_dir_all(parent.join("repo")).unwrap();
        assert_eq!(pick().await.unwrap(), "repo", "dossier vide");
        let fill = |name: &str| {
            std::fs::create_dir_all(parent.join(name)).unwrap();
            std::fs::write(parent.join(name).join("moi"), "x").unwrap();
        };
        fill("repo");
        std::fs::write(parent.join("repo-2"), "fichier").unwrap();
        assert_eq!(pick().await.unwrap(), "repo-3");
        #[cfg(unix)]
        {
            let link = parent.join("repo-3");
            std::os::unix::fs::symlink("absent", &link).unwrap();
            assert_eq!(pick().await.unwrap(), "repo-4", "lien cassé");
            std::fs::remove_file(link).unwrap();
        }
        (3..=20).for_each(|n| fill(&format!("repo-{n}")));
        assert_eq!(pick().await.unwrap(), "repo-21");
        fill("repo-21");
        assert_eq!(pick().await.unwrap_err(), "target_not_empty");
    }

    /// Le parent absent n'est créé que par le vrai clonage.
    #[tokio::test]
    async fn clone_local_repo() {
        let dir = tempfile::tempdir().unwrap();
        let (url, ctx) = bench(dir.path());
        let parent = dir.path().join("neuf").join("projets");
        let plan = dry(&ctx, ask(&url, &parent, "")).await;
        assert_eq!(plan.name, "repo");
        assert_eq!(Path::new(&plan.path), parent.join("repo"));
        assert!(!dir.path().join("neuf").exists());
        assert!(ctx.projects.operations.list().is_empty());

        let mut events = ctx.projects.events();
        begin(&ctx, ask(&url, &parent, "")).await.unwrap();
        let op = ctx.projects.operations.list().remove(0);
        assert_eq!((op.kind.as_str(), op.label.as_str()), ("clone", "repo"));
        let (phases, result) = ended(&mut events).await;
        let id = result.unwrap().project_id;
        assert!(phases.contains(&"Réception".to_owned()), "{phases:?}");
        assert_eq!(
            path_key(&path_of(&ctx, &id)),
            path_key(&parent.join("repo"))
        );
        assert_eq!(names(&parent), ["repo"]);
        assert!(ctx.projects.operations.list().is_empty());
        let projects = ctx.projects.db().projects().unwrap();
        assert_eq!((projects.len(), projects[0].name.as_str()), (1, "repo"));
    }

    #[tokio::test]
    async fn clone_failure_cleans_own_dir() {
        let dir = tempfile::tempdir().unwrap();
        let (_, ctx) = bench(dir.path());
        let url = file_url(&dir.path().join("absent"));
        let parent = dir.path().join("p");
        std::fs::create_dir(&parent).unwrap();
        for (parent, left) in [(parent.join("a").join("b"), 0), (parent.clone(), 0)] {
            let e = cloned(&ctx, ask(&url, &parent, "")).await.unwrap_err();
            assert_eq!(e.code, "git_failed");
            assert!(e.message.starts_with("fatal: "), "{}", e.message);
            assert!(!e.message.contains(STAGING), "{}", e.message);
            assert_eq!(names(&dir.path().join("p")).len(), left);
        }
        assert!(ctx.projects.db().projects().unwrap().is_empty());
        assert_eq!(ctx.projects.operations.list().len(), 2, "échecs gardés");
    }

    /// Dossier vide choisi comme cible : intact après un échec, rempli par un succès.
    #[tokio::test]
    async fn clone_never_removes_foreign_dir() {
        let dir = tempfile::tempdir().unwrap();
        let (url, ctx) = bench(dir.path());
        let parent = dir.path().join("p");
        std::fs::create_dir_all(parent.join("x")).unwrap();
        let bad = file_url(&dir.path().join("absent"));
        cloned(&ctx, ask(&bad, &parent, "x")).await.unwrap_err();
        assert_eq!(names(&parent), ["x"]);
        assert!(names(&parent.join("x")).is_empty());
        let id = cloned(&ctx, ask(&url, &parent, "x")).await.unwrap();
        assert_eq!(path_key(&path_of(&ctx, &id)), path_key(&parent.join("x")));
        assert_eq!(names(&parent), ["x"]);
    }

    /// Le dossier vide est remplacé, comme sous Unix, retiré d'abord, comme sous Windows ; un déplacement
    /// raté le laisse.
    #[test]
    fn empty_target_survives_a_failed_move() {
        for remove_first in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let (from, to) = (dir.path().join("a"), dir.path().join("b"));
            std::fs::create_dir(&to).unwrap();
            assert!(move_dir(&from, &to, remove_first).is_err());
            assert!(to.is_dir());
            std::fs::create_dir(&from).unwrap();
            std::fs::write(from.join("f"), "x").unwrap();
            if remove_first || cfg!(unix) {
                move_dir(&from, &to, remove_first).unwrap();
                assert_eq!(names(&to), ["f"]);
            }
            // Occupé : intact.
            std::fs::create_dir_all(&from).unwrap();
            std::fs::write(to.join("f"), "y").unwrap();
            assert!(move_dir(&from, &to, remove_first).is_err());
            assert_eq!(std::fs::read(to.join("f")).unwrap(), b"y");
        }
    }

    #[tokio::test]
    async fn clone_known_returns_existing() {
        let dir = tempfile::tempdir().unwrap();
        let (url, ctx) = bench(dir.path());
        let parent = dir.path().join("p");
        let id = cloned(&ctx, ask(&url, &parent, "")).await.unwrap();
        for again in [url.clone(), format!("{url}/"), format!("{url}/.git")] {
            assert_eq!(dry(&ctx, ask(&again, &parent, "repo")).await.name, "repo");
            assert_eq!(
                cloned(&ctx, ask(&again, &parent, "repo")).await.unwrap(),
                id
            );
        }
        assert_eq!(names(&parent), ["repo"]);

        // Un autre dépôt du même nom : à côté, puis reconnu à son tour.
        let elsewhere = dir.path().join("ailleurs");
        std::fs::create_dir(&elsewhere).unwrap();
        let other = file_url(&repo(&elsewhere));
        set_env(isolated_env(dir.path()));
        assert_eq!(dry(&ctx, ask(&other, &parent, "")).await.name, "repo-2");
        let second = cloned(&ctx, ask(&other, &parent, "")).await.unwrap();
        assert_ne!(second, id);
        assert_eq!(
            cloned(&ctx, ask(&other, &parent, "")).await.unwrap(),
            second
        );
        assert_eq!(names(&parent), ["repo", "repo-2"]);
    }

    /// Clone reconnu en `repo-2`, `repo` libéré depuis : le clone existant passe avant le nom libre.
    #[tokio::test]
    async fn known_clone_beats_an_earlier_free_name() {
        let dir = tempfile::tempdir().unwrap();
        let (url, ctx) = bench(dir.path());
        let parent = dir.path().join("p");
        std::fs::create_dir_all(parent.join("repo")).unwrap();
        std::fs::write(parent.join("repo").join("autre"), "x").unwrap();
        let id = cloned(&ctx, ask(&url, &parent, "")).await.unwrap();
        assert!(path_of(&ctx, &id).ends_with("repo-2"));
        std::fs::remove_dir_all(parent.join("repo")).unwrap();
        assert_eq!(dry(&ctx, ask(&url, &parent, "")).await.name, "repo-2");
        assert_eq!(cloned(&ctx, ask(&url, &parent, "")).await.unwrap(), id);
        assert_eq!(names(&parent), ["repo-2"]);
    }

    /// Clone du même dépôt resté non déclaré à la place visée (arrêt entre le déplacement et la
    /// déclaration) : un nouveau clonage le déclare, sans rien télécharger. Un dossier plein d'un autre
    /// dépôt, lui, reste pris.
    #[tokio::test]
    async fn undeclared_clone_is_declared() {
        let dir = tempfile::tempdir().unwrap();
        let (url, ctx) = bench(dir.path());
        let parent = dir.path().join("p");
        std::fs::create_dir(&parent).unwrap();
        sh_git(&parent, &["clone", "-q", &url, "repo"]);
        assert_eq!(dry(&ctx, ask(&url, &parent, "")).await.name, "repo");
        let id = cloned(&ctx, ask(&url, &parent, "")).await.unwrap();
        assert_eq!(
            path_key(&path_of(&ctx, &id)),
            path_key(&parent.join("repo"))
        );
        assert_eq!(names(&parent), ["repo"]);
        assert_eq!(ctx.projects.db().projects().unwrap().len(), 1);

        // Un autre dépôt sous `autre` : `cloned_from` échoue, le nom suivant est pris.
        let elsewhere = dir.path().join("ailleurs");
        std::fs::create_dir(&elsewhere).unwrap();
        let other = file_url(&repo(&elsewhere));
        set_env(isolated_env(dir.path()));
        sh_git(&parent, &["clone", "-q", &other, "autre"]);
        assert_eq!(dry(&ctx, ask(&url, &parent, "autre")).await.name, "autre-2");
    }

    /// Lien vers un clone de la même adresse ailleurs : jamais déclaré à travers le lien, la place
    /// reste prise.
    #[cfg(unix)]
    #[tokio::test]
    async fn linked_clone_is_not_adopted() {
        let dir = tempfile::tempdir().unwrap();
        let (url, ctx) = bench(dir.path());
        let elsewhere = dir.path().join("ailleurs");
        std::fs::create_dir(&elsewhere).unwrap();
        sh_git(&elsewhere, &["clone", "-q", &url, "repo"]);
        let parent = dir.path().join("p");
        std::fs::create_dir(&parent).unwrap();
        std::os::unix::fs::symlink(elsewhere.join("repo"), parent.join("repo")).unwrap();
        assert_eq!(dry(&ctx, ask(&url, &parent, "")).await.name, "repo-2");
    }

    /// Deux clonages de la même adresse en même temps (chaque git attend que l'autre ait fini) : un
    /// seul projet, un seul dossier.
    #[cfg(unix)]
    #[tokio::test]
    async fn overlapping_clones_give_one_project() {
        let dir = tempfile::tempdir().unwrap();
        let (url, ctx) = bench(dir.path());
        let marks = dir.path().join("marks");
        std::fs::create_dir(&marks).unwrap();
        let body = format!(
            "'REAL' \"$@\" || exit 1\ntouch '{0}/'$$\nn=0\n\
             until [ \"$(ls '{0}' | wc -l)\" -ge 2 ]; do\n\
             n=$((n+1)); [ $n -gt 400 ] && exit 1; sleep 0.05\ndone",
            marks.display()
        );
        fake_clone(dir.path(), &body);
        let parent = dir.path().join("p");
        let mut events = ctx.projects.events();
        for _ in 0..2 {
            begin(&ctx, ask(&url, &parent, "")).await.unwrap();
        }
        let first = ended(&mut events).await.1.unwrap().project_id;
        let second = ended(&mut events).await.1.unwrap().project_id;
        assert_eq!(first, second);
        assert_eq!(ctx.projects.db().projects().unwrap().len(), 1);
        assert_eq!(names(&parent), ["repo"]);
    }

    /// Projet dont le dossier a disparu : un autre dépôt n'y prend pas sa place, ni la confiance donnée à
    /// ses scripts.
    #[tokio::test]
    async fn missing_project_folder_is_not_reused() {
        let dir = tempfile::tempdir().unwrap();
        let (url, ctx) = bench(dir.path());
        let parent = dir.path().join("p");
        let id = cloned(&ctx, ask(&url, &parent, "")).await.unwrap();
        for empty in [false, true] {
            let _ = std::fs::remove_dir_all(parent.join("repo"));
            if empty {
                std::fs::create_dir(parent.join("repo")).unwrap();
            }
            assert_eq!(dry(&ctx, ask(&url, &parent, "")).await.name, "repo-2");
        }
        assert_ne!(cloned(&ctx, ask(&url, &parent, "")).await.unwrap(), id);
    }

    /// Projet dossier au fond d'un dépôt : l'`origin` de ce dépôt n'est pas la sienne.
    #[tokio::test]
    async fn folder_inside_a_repo_is_not_a_clone() {
        let dir = tempfile::tempdir().unwrap();
        let (url, ctx) = bench(dir.path());
        let source = dir.path().join("repo");
        sh_git(&source, &["config", "remote.origin.url", &url]);
        let inside = source.join("repo");
        std::fs::create_dir(&inside).unwrap();
        super::super::add::add(&ctx.projects, &inside, true)
            .await
            .unwrap();
        assert_eq!(dry(&ctx, ask(&url, &source, "")).await.name, "repo-2");
    }

    #[tokio::test]
    async fn bad_names_and_parents() {
        let dir = tempfile::tempdir().unwrap();
        let (url, ctx) = bench(dir.path());
        let file = dir.path().join("fichier");
        std::fs::write(&file, "x").unwrap();
        for dry_run in [false, true] {
            for (url, parent, name, code) in [
                (url.as_str(), file.clone(), "", "invalid_parent"),
                (&url, file.join("a"), "", "invalid_parent"),
                (&url, "projets".into(), "", "invalid_parent"),
                (&url, dir.path().join("x/../p"), "", "invalid_parent"),
                (&url, dir.path().into(), "a/b", "invalid_name"),
                (&url, dir.path().into(), "..", "invalid_name"),
                (&url, dir.path().into(), r"a\b", "invalid_name"),
                (
                    &url,
                    dir.path().into(),
                    "https://u:s3cret@h",
                    "invalid_name",
                ),
                ("https://u:s3cret@h", dir.path().into(), "", "invalid_name"),
                (
                    "ext::s3cret",
                    dir.path().into(),
                    "",
                    "transport_not_allowed",
                ),
            ] {
                let req = v1::ProjectClone {
                    dry_run,
                    ..ask(url, &parent, name)
                };
                let e = start(&ctx, req).await.unwrap_err();
                assert_eq!(e.code, code, "{parent:?} {name}");
                assert!(!e.message.contains("s3cret"), "{}", e.message);
            }
        }
        assert!(ctx.projects.operations.list().is_empty());
    }

    /// Parent où l'on ne peut rien créer : son erreur à lui, pas `git_missing`.
    #[cfg(unix)]
    #[tokio::test]
    async fn unwritable_parent_has_its_own_error() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let (url, ctx) = bench(dir.path());
        let locked = dir.path().join("p");
        std::fs::create_dir(&locked).unwrap();
        let rights = |mode| std::fs::set_permissions(&locked, PermissionsExt::from_mode(mode));
        rights(0o555).unwrap();
        for parent in [locked.clone(), locked.join("a")] {
            let e = cloned(&ctx, ask(&url, &parent, "")).await.unwrap_err();
            assert_eq!(e.code, "invalid_parent");
        }
        rights(0o755).unwrap();
        assert!(names(&locked).is_empty());
    }

    /// Annulé au milieu de la réception : git et son enfant meurent, puis dossiers et parents créés partent.
    #[cfg(unix)]
    #[tokio::test]
    async fn cancel_clone_cleans() {
        let dir = tempfile::tempdir().unwrap();
        let (url, ctx) = bench(dir.path());
        let pid = dir.path().join("pid");
        let body = format!(
            "mkdir -p \"DEST/.git/objects\"\necho x > \"DEST/.git/objects/moitie\"\n\
             sleep 60 &\necho \"$$ $! DEST\" > '{0}.tmp'\nmv '{0}.tmp' '{0}'\nwait",
            pid.display()
        );
        fake_clone(dir.path(), &body);
        let parent = dir.path().join("p");
        let mut events = ctx.projects.events();
        let op = begin(&ctx, ask(&url, &parent.join("a"), "")).await.unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while !pid.exists() {
            assert!(std::time::Instant::now() < deadline, "git jamais lancé");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let text = std::fs::read_to_string(&pid).unwrap();
        let mut words = text.split_whitespace();
        let pids = [(); 2].map(|()| words.next().unwrap().parse::<i32>().unwrap());
        let staging = Path::new(words.next().unwrap());
        assert!(staging.join(".git/objects/moitie").exists());
        assert_eq!(staging.parent().unwrap(), parent.join("a"));
        operations::cancel(&ctx.projects, &op).unwrap();
        assert_eq!(ended(&mut events).await.1.unwrap_err().code, "cancelled");
        assert!(!parent.exists());
        // SAFETY: `kill(pid, 0)` ne fait que tester l'existence de processus lancés par ce test.
        let alive = |pid: i32| unsafe { libc::kill(pid, 0) } == 0;
        assert!(!alive(pids[0]), "git vivant");
        while alive(pids[1]) {
            assert!(std::time::Instant::now() < deadline, "enfant vivant");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// Barrière d'écriture tenue ailleurs : le clone est quand même déplacé et lu par git, seule
    /// l'écriture en base l'attend (contrat d'`OpCtx`).
    #[tokio::test]
    async fn settle_takes_the_gate_only_to_write() {
        let dir = tempfile::tempdir().unwrap();
        let (url, ctx) = bench(dir.path());
        let parent = dir.path().join("p");
        let mut events = ctx.projects.events();
        let held = ctx.writes.hold().await;
        begin(&ctx, ask(&url, &parent, "")).await.unwrap();
        let moved = async {
            while !parent.join("repo").join(".git").exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        let moved = tokio::time::timeout(Duration::from_secs(10), moved).await;
        let declared = ctx.projects.db().projects().unwrap().len();
        drop(held);
        assert!(moved.is_ok(), "déplacement attendu sans la barrière");
        assert_eq!(declared, 0, "écrit sans la barrière");
        let id = ended(&mut events).await.1.unwrap().project_id;
        assert_eq!(
            path_key(&path_of(&ctx, &id)),
            path_key(&parent.join("repo"))
        );
    }

    /// Cible remplie par un autre pendant le clonage : le nom libre suivant.
    #[cfg(unix)]
    #[tokio::test]
    async fn target_taken_meanwhile() {
        let dir = tempfile::tempdir().unwrap();
        let (url, ctx) = bench(dir.path());
        let parent = dir.path().join("p");
        let theirs = parent.join("repo");
        let body = format!(
            "mkdir '{0}' && echo x > '{0}/moi'\nexec 'REAL' \"$@\"",
            theirs.display()
        );
        fake_clone(dir.path(), &body);
        let id = cloned(&ctx, ask(&url, &parent, "")).await.unwrap();
        assert!(path_of(&ctx, &id).ends_with("repo-2"));
        assert_eq!(names(&theirs), ["moi"]);
        assert_eq!(names(&parent), ["repo", "repo-2"]);
    }

    /// Dépôt cloné mais pas déclaré : gardé, à sa place, et l'erreur dit où.
    #[cfg(unix)]
    #[tokio::test]
    async fn undeclared_clone_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let (url, ctx) = bench(dir.path());
        let parent = dir.path().join("p");
        let git = dir.path().join("bin/git");
        let body = format!(
            "'REAL' \"$@\" || exit 1\n\
             printf '#!/bin/sh\\necho \"fatal: detected dubious ownership\" >&2\\nexit 128\\n' > '{0}.tmp'\n\
             chmod 755 '{0}.tmp'\nmv '{0}.tmp' '{0}'",
            git.display()
        );
        fake_clone(dir.path(), &body);
        let e = cloned(&ctx, ask(&url, &parent, "")).await.unwrap_err();
        assert_eq!(e.code, "dubious_ownership");
        let path = parent.join("repo");
        assert!(e.message.contains(path.to_str().unwrap()), "{}", e.message);
        assert!(path.join(".git").exists());
    }

    /// `insteadOf` vers une commande, permise par la configuration de git : refusé quand même.
    #[tokio::test]
    async fn rewritten_url_runs_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (_, ctx) = bench(dir.path());
        let config = dir.path().join("gitconfig");
        let mut text = std::fs::read_to_string(&config).unwrap();
        text += "[protocol]\n\tallow = always\n[protocol \"ext\"]\n\tallow = always\n\
                 [url \"ext::sh -c touch% lance \"]\n\tinsteadOf = https://h/\n";
        std::fs::write(&config, text).unwrap();
        let req = ask("https://h/r", &dir.path().join("p"), "");
        let e = cloned(&ctx, req).await.unwrap_err();
        assert!(
            e.message.contains("transport 'ext' not allowed"),
            "{}",
            e.message
        );
    }

    /// Git qui répète l'URL reçue : ni l'erreur, ni les évènements, ni la liste ne la portent.
    #[cfg(unix)]
    #[tokio::test]
    async fn secrets_never_leave() {
        let dir = tempfile::tempdir().unwrap();
        let (_, ctx) = bench(dir.path());
        let body = "printf 'Receiving objects: 42%% (1/2)\\rCloning into DEST\\n' >&2\n\
                    echo \"fatal: unable to access 'URL/' in DEST\" >&2\nexit 128";
        fake_clone(dir.path(), body);
        let parent = dir.path().join("p");
        for url in [
            "https://user:s3cret@h/org/repo.git",
            "https://s3cret@h/org/repo.git",
            "https://user:x/s3cret@h/org/repo.git",
            "https://h/org/repo.git?access_token=s3cret",
            "user:s3cret@h/org/repo.git",
        ] {
            let mut events = ctx.projects.events();
            let op = begin(&ctx, ask(url, &parent, "")).await.unwrap();
            let mut seen = String::new();
            loop {
                let event = events.recv().await.unwrap();
                seen += &format!("{event:?}");
                if let Some(v1::event::Kind::OperationDone(_)) = event.kind {
                    break;
                }
            }
            let failed = ctx.projects.operations.list().remove(0);
            seen += &format!("{failed:?}");
            assert!(!seen.contains("s3cret"), "{seen}");
            assert_eq!(failed.label, "repo");
            let message = failed.error.unwrap().message;
            assert!(
                message.starts_with("fatal: unable to access '"),
                "{message}"
            );
            assert!(message.contains("***"), "{message}");
            let target = parent.join("repo");
            assert!(message.ends_with(target.to_str().unwrap()), "{message}");
            operations::cancel(&ctx.projects, &op).unwrap();
        }
    }

    /// Deux clonages du même dépôt à la fois : un seul projet, une seule copie, ou deux copies distinctes ;
    /// jamais l'une dans l'autre.
    #[tokio::test]
    async fn concurrent_clones_do_not_mix() {
        let dir = tempfile::tempdir().unwrap();
        let (url, ctx) = bench(dir.path());
        let parent = dir.path().join("p");
        let mut events = ctx.projects.events();
        begin(&ctx, ask(&url, &parent, "")).await.unwrap();
        begin(&ctx, ask(&url, &parent, "")).await.unwrap();
        let a = ended(&mut events).await.1.unwrap().project_id;
        let b = ended(&mut events).await.1.unwrap().project_id;
        let projects = ctx.projects.db().projects().unwrap().len();
        assert_eq!(names(&parent).len(), projects);
        assert_eq!(projects, if a == b { 1 } else { 2 });
    }
}
